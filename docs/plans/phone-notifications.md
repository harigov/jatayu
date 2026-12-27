# Notifications in the phone app

The phone app (`crates/jatayu-app` on iOS and Android) is the remote way to
talk to the assistant. While it is closed, the computer reaches it by push:
through Apple's push service (APNs) for an iPhone, through Google's FCM for
an Android phone, both through the project's relay (`docs/relay.md`). An
iPhone built with its owner's own Apple key can also be pushed to directly.

This makes the phone app the place things end up:

1. **The computer pushes to the iPhone app** through Apple's push service
   (APNs) and to the **Android app** through Firebase Cloud Messaging (FCM).
2. **With the app reachable, it is the last stop.** Notices, questions,
   routine results, updates and calls go to the app. When no phone app can be
   reached, they go to the app's own conversation and/or by email (the
   account chosen in `NoticeSettings::email_from`).
3. **The app shows its notifications with the system's own notification
   centre**, in front or behind, never as a toast in the page. An iPhone rings
   with CallKit through PushKit VoIP pushes; an Android phone rings with a
   full-screen call notification.

## Words used here

- **phone**: any push subscription -- a browser's (Web Push) or the app's.
  `PersonNow::phone`, `Service::has_phone`.
- **app**: the phone app on an iPhone or an Android phone, registered for
  pushes, with a working relay pass (or, on an iPhone built with its owner's
  own key, that key saved), still paired, and not refusing pushes.
  `PersonNow::app`, `Service::has_phone_app`.
- An iPhone with the app but **no relay pass and no Apple key** is listed in
  Settings as waiting for the key and is *not* reachable.

With `app` false a browser with the web app's notifications behaves as before.

## 1. Server: sending to Apple and Google (`jatayu-service/src/push`)

### Stored (`Vault::push_secret`, one sealed JSON value; no schema step)

```rust
struct Stored { key: String, phones: Vec<Phone>, #[serde(default)] apple: Option<AppleKey> }
struct AppleKey { key_id: String, team_id: String, key: String /* the .p8's PKCS#8, base64url */ }
struct Phone {
    .., // as today; for an Apple phone `endpoint` is the device token in lower-case hex,
        // for an Android phone its FCM registration token; p256dh/auth are "" unless it has a `pass`
    #[serde(default)] kind: PhoneKind,          // Web (default) | Apple (app) | Google (android)
    #[serde(default)] topic: Option<String>,    // the app's bundle id, or Android package name
    #[serde(default)] sandbox: bool,            // Apple's development environment
    #[serde(default)] device: Option<String>,   // the paired device that registered it
    #[serde(default)] pass: Option<String>,
    #[serde(default)] voip_pass: Option<String>, // relay pass for the APNs VoIP token
    #[serde(default)] voip: Option<String>,      // APNs VoIP token, lower-case hex
}
```

### Commands (`domains/phones.rs`, scope `Agent`, change `Notice / Updated` where they write)

| command | args | returns |
|---|---|---|
| `apple_push_key` | – | `ApplePushKey \| null` = `{ keyId, teamId }`, never the key |
| `save_apple_push_key` | `{ key, keyId, teamId }` | `ApplePushKey` |
| `clear_apple_push_key` | – | `void` |
| `add_app_phone` | `{ platform?, token, topic, sandbox?, label?, preview?, pass?, voipPass?, p256dh?, auth?, voip? }` | `PushPhone` |
| `hold_call` | `{ call }` | `void` (what `RingAction::Opening` does, for a signed-in app: no token) |

`PushPhone` gains `kind: 'web' | 'app' | 'android'` and `reachable: boolean`
(false: an iPhone app with no relay pass and no Apple key, or three refusals in
a row). `platform` is `"ios"` (default) or `"android"`; an Android phone needs
a relay pass and keys. `remove_push_phone {endpoint}` and
`list_push_phones {mine}` take the device or FCM token as the endpoint.

`save_apple_push_key` accepts the `.p8` file's PEM text (or its bare base64),
checks it is a P-256 key (`ring`), that `keyId` and `teamId` are 10
letters/digits (trimmed, upper-cased). It is a credential: it keeps the rule
the other saved keys of the person's own keep (see `save_web_search`,
`save_health_keys`). It is never logged and never returned.

### `push/apns.rs`

`POST https://api.push.apple.com/3/device/<token>` (`api.sandbox.push.apple.com`
when `sandbox`), HTTP/2, headers `authorization: bearer <JWT>`, `apns-topic`,
`apns-push-type: alert`, `apns-priority` (10, or 5 for quiet),
`apns-expiration` (now + ttl, seconds), `apns-collapse-id`. The JWT is ES256,
header `{alg, kid}`, claims `{iss: team, iat}`, kept 40 minutes (Apple refuses
tokens older than 60 and ones renewed more often than every 20).

Collapse id: `push::collapse_id(tag)` = the tag itself when it is at most 64
bytes, otherwise the first 32 hex digits of its SHA-256. The app's own
notification for the same thing uses the same function, so one replaces the
other.

Body:

```json
{ "aps": { "alert": { "title": "", "body": "" }, "sound": "default",
           "thread-id": "<kind or source>", "interruption-level": "active" },
  "jatayu": { "kind": "notice", "tag": "", "url": "/?notice=<id>",
              "call": "<id>", "conversation": "<id>" } }
```

`interruption-level`: `passive` and no sound for `Urgency::Quiet`; `active`
otherwise (`time-sensitive` needs an entitlement the app does not have). A
ringing call's **token is never sent through Apple**: the payload is not
sealed. The url of a call is `/?call=<id>`.

Answers: 200 ok; 410, or 400 `BadDeviceToken` from both environments: gone
(forgotten); `BadDeviceToken` or `BadEnvironmentKeyInToken` from one: try the
other once, and remember which took it -- a key for one environment only never
has a phone forgotten; 403 `ExpiredProviderToken`: forget the kept token and
try once more; Apple not reached, 429 or 5xx: not sent, and not counted against
the phone; 403 `InvalidProviderToken`, and anything else: failed, with Apple's
reason in plain words.

`cargo test -p jatayu-service --lib apple_itself -- --ignored` asks Apple itself,
with a key it does not know.

### Rules

- **Apple can read the title and the body.** What goes in them keeps the
  lock-screen rule (`channels::may_show_words`): private domains send a title
  and no words. Settings says so where the key is entered.
- **A phone whose device was unpaired gets nothing more.**
  `Service::set_device_check(Arc<dyn Fn(&str) -> bool + Send + Sync>)` is
  installed by the host (`jatayu-server/src/host.rs`) over its `Registry`;
  `push_to_phones` and the reachable count forget an app whose device is gone.
  With no check installed every device counts as paired.
- `add_app_phone` takes the device from the caller (`Caller::Device`), and
  registering a token again replaces its entry.
- Only `api.push.apple.com` and `api.sandbox.push.apple.com` are ever posted
  to (a test injects its own listener).

### What the rest of the service calls

```rust
pub(crate) enum Urgency { Quiet, Normal, High }   // Quiet: the app only, silently; skipped for browsers
impl Service {
    pub(crate) async fn has_phone_app(self: &Arc<Self>) -> bool;
    pub(crate) fn phone_app_count(&self, vault: &Arc<Vault>) -> usize;   // blocking read the first time, as phone_count
}
pub(crate) struct Payload { .., notice: Option<NoticeId> }
pub enum CallDelivered { PickedUp, Declined, LeftOnPhone { why: String }, NotRung { why: String } }
```

## 2. Router and deliveries

- `PersonNow.app: bool` (`serde(default)`), filled beside `phone` and `email`.
- `phone_channel`: a phone app or browser phone → `Push`; else `Email` when a
  mail account is chosen in `NoticeSettings::email_from`; else `None`.
- `next_escalation`: the ladder is `Desktop → Push → Email → Call`; `Email` is
  a rung only when there is no app or a push has already failed.
- The legacy rule (`plan`, "on the desktop as before"): in quiet hours, with
  the app, what is not critical is pushed `Urgency::Quiet` instead of not at
  all. (Delivery works out Quiet from the person's quiet hours and the
  notice's urgency; `plan` only stops leaving it out.) `told_otherwise` stays.
- `push_payload`: `notice: Some(id)`, `url: "/?notice=<id>"` when the notice
  takes an answer, `/?conversation=<id>` when it belongs to one, else the app
  it is about (`/?app=mail`), else the notice. A private notice that takes an
  answer has the body "Needs your answer."
- The panel's fallback (a card nobody could be shown) goes to the phone when
  there is a phone app, otherwise by email when an account is chosen, else it
  stays in the app's own conversation.
- `reach::deliver_update`: with the app, an update is a phone notification,
  which the router pushes; otherwise it goes by email when that is set.
- `call_owner`: an answered call is `CallDelivered::PickedUp`; a declined one
  is `Declined`. Once an *app* phone took the ring, an unanswered call ends
  there -- `CallDelivered::LeftOnPhone` -- with the missed call on the phone,
  which opens the call's conversation. When no phone could ring, or only a
  browser rang and nobody answered, it is `NotRung` and the caller sends the
  result its usual way (a notification, an email).
- The assistant's own contact (`agent/proactive`): pushes when there is an
  app, and records the contact as `Push`.
- Reminders, deadline reminders and what the assistant's own tasks came to
  ("Your phone"): `Service::tell_phone` pushes to the app first; when no
  phone takes it, it goes by email when an account is chosen.
- Routine results: `Delivery.phone: bool` ("Your phone"), `Delivery.email`,
  `DeliveredTo::Phone`. A result that is a call rings the app first. The push
  says the routine's name and nothing of the result (it is private); its url
  opens the run's conversation. When no phone could be reached, the result
  goes by email when an account is chosen, else it stays in the app.
- **Questions** (`PhoneAsker`, `service/src/asking_phone.rs`): a run, a project
  or a job that needs a yes or an answer, with the app reachable, raises a
  notice from the `questions` source with the answers on it and
  `Reply::Ask { id, words }`, pushed and waited on (`DESK_WAIT`). `answer_notice`
  resolves it. It implements `Asker` and is used wherever one is needed
  (`owner_asker`, `scheduler::reach_for`, `jobs::answer`) while the app is
  reachable, beside the desk as today; with no app nothing changes.
  Dropped unanswered, its notice is withdrawn. The notice is the record:
  `Asker::records()` is true, so the gate and `RecordingAsker` raise no second
  one. It goes to the phone alone (`Service::notice_on`); when no phone takes
  it, it goes by email when an account is chosen.
- Notices answered from a paired device are recorded as answered on `Push`.

## 3. The app

`crates/jatayu-phone` (plugin) -- Swift, Kotlin and Rust:

```rust
pub struct NotifyStatus { pub permission: Permission /* granted | denied | ask | unsupported */ }
pub struct PushToken { pub token: String, pub topic: String, pub sandbox: bool }
pub struct Post { pub id: String, pub title: String, pub body: Option<String>, pub url: Option<String>, pub quiet: bool }
impl Phone {
    async fn notify_status(&self) -> Result<NotifyStatus>;
    async fn notify_ask(&self) -> Result<NotifyStatus>;       // shows the system's question
    async fn register_push(&self) -> Result<PushToken>;       // iOS only
    async fn unregister_push(&self) -> Result<()>;
    async fn post_notification(&self, post: Post) -> Result<()>;
    async fn clear_notifications(&self, ids: Vec<String>) -> Result<()>;
    async fn take_opened(&self) -> Result<Option<String>>;    // url of the last tapped notification, once
}
// and an event, `notification-opened`, when one is tapped while the app runs
```

- tao's `AppDelegate` (vendored, `vendor/tao`) gains
  `application:didRegisterForRemoteNotificationsWithDeviceToken:` and
  `…didFailToRegister…`, which post `NSNotification`s named
  `JatayuDidRegisterForRemoteNotifications` (object: the `NSData` token) and
  `JatayuDidFailToRegisterForRemoteNotifications` (object: the `NSError`).
- The plugin is the `UNUserNotificationCenter` delegate: in front, a
  notification is still shown (banner, list, sound, badge); a second one with
  the same identifier inside 15 seconds is shown in the list only. A tap
  stores `jatayu.url` and raises the event. `tauri-plugin-notification`'s
  delegate would show nothing for a push and crash on one it did not make.
- `aps-environment` in the entitlements.

Shell (`jatayu-app/src/phone/notify.rs`), commands for the page:

| command | returns |
|---|---|
| `phone_notify` | `PhoneNotify { supported, push, permission, on, registered, phone, problem }` |
| `set_phone_notify { on }` | `PhoneNotify` (on: asks permission, registers, adds the phone; off: removes it) |
| `sync_phone_notify` | `PhoneNotify` (no question asked: registers again when on and allowed; run as the app opens, so a phone removed on the computer comes back while its switch is on) |
| `take_opened_notification` | `string \| null` |
| `clear_notifications { keys }` | `void` |

`push` is true where a closed app can be reached (iOS). The event
`phone://notification-opened` carries the url. On defaults to true; the choice
is kept in the phone's own config. Signing out or forgetting the computer
removes the phone, and so do turning the switch off and a token Apple
replaced; a computer that could not be told is kept in `leaving` and told on a
later pass. `notice/plugin.rs` posts through the plugin on iOS and
Android, with `collapse_id(key)` as the identifier.

## 4. The page

- On the phone app a notification for the person goes to the system
  (`notify-policy.ts`), focused or not. Feedback on a tap just made stays a
  toast.
- After pairing, and once at start, `sync_phone_notify`; if permission was
  never asked for, ask once, at a natural moment.
- Settings → Notices → Your phone: this phone's switch and state, the Apple
  key form, the list with what each is and whether it is reached.
- A tap: `/?notice=<id>` opens Notices at it, `/?call=<id>` the call card
  (`hold_call` first), `/?conversation=<id>` the conversation, `/?app=<app>`
  that app.
- Routines and briefs offer "Your phone" for results.

## Phones ringing, and Android

- **Android pushes through FCM via the relay.** The Android app registers its
  FCM registration token with the relay (`platform: "google"`) and gets a
  pass; notices and calls go through the relay sealed for the phone, as an
  iPhone's do. The app shows notices with the system's notification centre.
- **An iPhone rings with CallKit.** It registers its PushKit VoIP token with
  the relay (`platform: "ios-voip"`) and gets a VoIP pass, or, without a
  relay, sends the token with its owner's Apple key. The computer posts a VoIP
  push (no `aps`, the payload readable) with `apns-push-type: voip`; the app
  shows a CallKit incoming call from "Jatayu", ended as unanswered after 45 s.
- **An Android phone rings with a full-screen call notification.** An FCM
  data message whose payload kind is `call` shows a ringing call notification
  (gone after 45 s); kinds `notice`, `missedCall` and `test` post an ordinary
  notification. Answering brings the app forward; ending or declining in the
  system UI ends the call.

## Since

- **Sealed, through a relay**: docs/relay.md. A build with a relay's address
  needs no Apple key; an Android phone always uses the relay.
- **What notifications show** is chosen on the phone: `set_phone_preview` in
  the app, `set_push_preview` for a browser (`push::Preview`).
- **Reminders and events** for three days ahead are scheduled on the iPhone
  (`phone_reminders`, `hold_phone_reminders`), and not pushed to a phone that
  holds them (`push::HeldReminder`). The phone lets go of one only once the
  computer knows, and goes on listing those it has just shown.
- **Android** schedules the same reminders but does not hold them: the server
  keeps pushing to it, and the phone shows each once, by key and moment. It
  says which it has, so that those finished or moved since are withdrawn with a
  push that shows nothing (`PayloadKind::Withdraw`).
  Deadlines and medication doses are scheduled ahead too.
