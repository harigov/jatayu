# Notifications in the phone app

Until now the phone app (`crates/jatayu-app` on iOS and Android) told nobody
anything once it was closed, and while it was open it showed a toast inside
its own page. The router (`notices`) did not know the app existed: a phone was
either a browser with the web app on its home screen (Web Push) or the owner's
Matrix chat. So everything that needed the person while they were out went to
Matrix.

This plan makes the phone app the place things end up:

1. **The computer pushes to the iPhone app itself**, through Apple's push
   service (APNs), with a key of the person's own.
2. **With the app reachable, it is the last stop.** Notices, questions,
   routine results, updates and calls go to the app. The chat is used for what
   the person explicitly sends there, for conversations that came from there,
   and as the fallback when the phone cannot be reached.
3. **The app shows its notifications with the system's own notification
   centre**, in front or behind, never as a toast in the page.

## Words used here

- **phone**: any push subscription -- a browser's (Web Push) or the app's.
  `PersonNow::phone`, `Service::has_phone`.
- **app**: the iPhone app, registered with Apple, with an Apple key saved, and
  not refusing pushes. `PersonNow::app`, `Service::has_phone_app`.
- A phone with the app but **no Apple key** is listed in Settings as waiting
  for the key and is *not* reachable: everything goes on as before.

With `app` false nothing in this plan changes what happens (a phone with the
web app's notifications and Matrix behaves exactly as before).

## 1. Server: sending to Apple (`jatayu-service/src/push`)

### Stored (`Vault::push_secret`, one sealed JSON value; no schema step)

```rust
struct Stored { key: String, phones: Vec<Phone>, #[serde(default)] apple: Option<AppleKey> }
struct AppleKey { key_id: String, team_id: String, key: String /* the .p8's PKCS#8, base64url */ }
struct Phone {
    .., // as today; for an Apple phone `endpoint` is the device token in lower-case hex and p256dh/auth are ""
    #[serde(default)] kind: PhoneKind,          // Web (default) | Apple
    #[serde(default)] topic: Option<String>,    // the app's bundle id
    #[serde(default)] sandbox: bool,            // Apple's development environment
    #[serde(default)] device: Option<String>,   // the paired device that registered it
}
```

### Commands (`domains/phones.rs`, scope `Agent`, change `Notice / Updated` where they write)

| command | args | returns |
|---|---|---|
| `apple_push_key` | – | `ApplePushKey \| null` = `{ keyId, teamId }`, never the key |
| `save_apple_push_key` | `{ key, keyId, teamId }` | `ApplePushKey` |
| `clear_apple_push_key` | – | `void` |
| `add_app_phone` | `{ token, topic, sandbox, label }` | `PushPhone` |
| `hold_call` | `{ call }` | `void` (what `RingAction::Opening` does, for a signed-in app: no token) |

`PushPhone` gains `kind: 'web' | 'app'` and `reachable: boolean` (false: an app
with no Apple key, or three refusals in a row). `remove_push_phone {endpoint}`
and `list_push_phones {mine}` take the device token as the endpoint.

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
pub enum CallDelivered { .., LeftOnPhone { why: String } }
```

## 2. Router and deliveries

- `PersonNow.app: bool` (`serde(default)`), filled beside `phone`.
- `phone_channel`: app → always `Push`, answers or not (a tap opens the
  question). Otherwise as today.
- `next_escalation`: with the app, the chat is not a rung unless a push has
  already failed; `Desktop → Push → Call`.
- A standing request or a source's choice that names the chat is still
  honoured.
- The legacy rule (`plan`, "on the desktop as before"): in quiet hours, with
  the app, what is not critical is pushed `Urgency::Quiet` instead of not at
  all. (Delivery works out Quiet from the person's quiet hours and the
  notice's urgency; `plan` only stops leaving it out.) `told_otherwise` stays.
- `push_payload`: `notice: Some(id)`, `url: "/?notice=<id>"` when the notice
  takes an answer, `/?conversation=<id>` when it belongs to one, else the app
  it is about (`/?app=mail`), else the notice. A private notice that takes an answer has the body "Needs
  your answer."
- The panel's fallback (a card nobody could be shown) goes to the phone when
  there is an app, the chat otherwise.
- `reach::deliver_update`: with the app, chat outlets are skipped unless the
  job's conversation came from a chat; it is then a notification, which the
  router pushes.
- `call_owner`: once an *app* phone took the ring, unanswered or declined ends
  there -- `CallDelivered::LeftOnPhone` -- with the missed call on the phone.
  It opens the call's conversation. No phone, or none that took it: the chat,
  as before.
- The assistant's own contact (`agent/proactive`): pushes when there is an
  app, and records the contact as `Push`.
- Reminders, deadline reminders and what the assistant's own tasks came to
  (`ReminderTo::Chat`, "Your phone"): `Service::tell_phone` pushes to the app
  first; the chat is written to only when no phone took it.
- Routine results: `Delivery.phone: bool` ("Your phone"), `DeliveredTo::Phone`.
  `chat: Some(link)` with an app reachable is delivered to the phone instead;
  when the phone does not take it, to the chat. A phone delivery with no app
  falls back to the first running chat, else it stays in the app. The push
  says the routine's name and nothing of the result (it is private); its url
  opens the run's conversation. A result that is a call rings the app first.
- **Questions** (`PhoneAsker`, `service/src/asking_phone.rs`): a run, a project
  or a job that needs a yes or an answer, with the app reachable, raises a
  notice from the `questions` source with the answers on it and
  `Reply::Ask { id, words }`, pushed and waited on (`DESK_WAIT`). `answer_notice`
  resolves it. It implements `Asker` and replaces the chat's asker wherever one
  was used (`owner_asker`, `scheduler::reach_for`, `jobs::answer`) while the
  app is reachable, beside the desk as today; with no app nothing changes.
  Dropped unanswered, its notice is withdrawn. The notice is the record:
  `Asker::records()` is true, so the gate and `RecordingAsker` raise no second
  one. It goes to the phone alone (`Service::notice_on`), and when no phone
  takes it, the same question is put in the chat too; the first answer wins.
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
- Settings → Notices → Your phone: this iPhone's switch and state, the Apple
  key form, the list with what each is and whether it is reached.
- A tap: `/?notice=<id>` opens Notices at it, `/?call=<id>` the call card
  (`hold_call` first), `/?conversation=<id>` the conversation, `/?app=<app>`
  that app.
- Routines and briefs offer "Your phone" for results.

## What it does not do

- **Android**: no push to a closed app. Google's needs a Firebase project,
  which is a Google account of the project's; Android shows system
  notifications while the app runs.
- **No ringing call screen** (CallKit and VoIP pushes): a call is a
  notification.

## Since

- **Sealed, through a relay**: docs/relay.md. A build with a relay's address
  needs no Apple key.
- **What notifications show** is chosen on the phone: `set_phone_preview` in
  the app, `set_push_preview` for a browser (`push::Preview`).
- **Reminders and events** for three days ahead are scheduled on the iPhone
  (`phone_reminders`, `hold_phone_reminders`), and not pushed to a phone that
  holds them (`push::HeldReminder`). The phone lets go of one only once the
  computer knows, and goes on listing those it has just shown.
