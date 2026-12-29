# The push relay

Apple and Google take a notification for the phone app only from the app's
developer. A person's computer cannot push to their phone by itself, and the
developer's keys cannot be shipped inside an open-source app. So the project
runs one small server that holds the keys and passes notifications on:

```text
the person's computer -> relay -> Apple or Google -> their phone
```

It is `crates/jatayu-relay`: one program, no database, and nothing of the rest
of Jatayu in it.

**The address is built in.** Put `https://push.example.com` in
`crates/jatayu-service/push-relay.txt` and commit it: every app and server
built after that uses the relay. The project's runs on Cloud Run (below), at
`https://relay.getjatayu.app` (Cloud Run's own address is
`https://jatayu-relay-988298294820.us-central1.run.app`). While the file is
empty, the iPhone app is pushed to with a key of the person's own
(`docs/mobile.md`), which also stays for people who build the app themselves,
under an id of their own: the relay pushes to one app, `relay::APP`.

On the phone, the app makes a key pair and registers; the computer seals for
that key and sends (`jatayu_service::push::relay`); and the phone opens what
arrives. On the iPhone the notification service extension,
`app.jatayu.Jatayu.NotificationService`, opens it
(`crates/jatayu-phone/ios/Sources/Sealed.swift`, which
`scripts/check-sealed.sh` checks against RFC 8291's example); a call arrives
as an Apple VoIP push and rings through CallKit. On Android an FCM data
message wakes the app, which opens it and posts the notification or, for a
call, the full-screen ringing notification.

## What it knows

- **Not what a notification says.** The computer seals it for the phone. A
  push with readable words in a field of its own is refused. What Apple is
  given to show is "You have a new notification.", which the iPhone replaces
  once it has run the app's extension, and Android's data message carries no
  words but the sealed payload itself.
- **It does see** the phone's push address, the network address of the
  computer that sends and of a phone that registers, when, how big, how urgent,
  and the `collapse` id, which a computer must therefore hash rather than name
  things in.
- **The relay keeps none of that and writes no request logs.** A phone's push
  address is inside its *pass*, sealed with the relay's secret, and the computer
  sends the pass with every push. Rate limits are counted in memory.
- **What it runs on may keep its own.** The project's relay runs on Google
  Cloud, which may keep request logs with network addresses for up to 30 days.
  `cloud-run.sh` excludes them from the project's `_Default` log sink. None of
  those logs holds what a notification says.
- **Who may register:** anybody who knows a phone's push token, which is the
  app on that phone. Apple's App Attest could prove it is the real app; it is
  not checked, since a pass lets its holder send only a notification the phone
  cannot open.

A stolen pass can make a phone show the fixed sentence, at most 60 at once and
then two a minute, until it expires (180 days).

## When a notification says little

Each general sentence has its own cause, so what a vague notification says is
where to look. "Something new in Jatayu." means the phone is set to hide the
words. "Open Jatayu to see what this is." means the push could not be opened
(on an iPhone, most often not unlocked since a restart) or held nothing sealed;
a browser says it of a push it cannot read. "You have a new notification." is
the relay's own, so on a phone it means iOS never ran the app's code, or the
app there is older than these sentences. "Open Jatayu to read this." is not a
fault: the words are private and the phone is set to be careful, or there was
nothing to add to the title.

## Deploy it

You need a server (the smallest there is: 1 GB is plenty), a name that points
at it, and Apple's push key (`.p8`, for **Sandbox & Production**). For Android,
also make the Firebase app with `infra/firebase` and set
`JATAYU_RELAY_FCM_PROJECT` when deploying.

1. Make an Ubuntu server, such as a DigitalOcean Droplet, with your SSH key on
   it. Leave ports 22, 80 and 443 open.
2. Give the name an `A` record with the server's address.
3. On your own computer, with Docker running:

   ```sh
   crates/jatayu-relay/deploy/deploy.sh root@SERVER push.example.com ~/AuthKey_ABCDE12345.p8
   ```

That installs Docker there if it is missing, builds the relay here and sends it,
makes its secret, gets an HTTPS certificate, and waits until Apple has said it
accepts the key. The key id is read from the file's name, and the team and the
app from `tauri.conf.json`.

- **Update:** `deploy.sh root@SERVER`. It is away for a few seconds.
- **Change the key or the name:** the first command again.
- **Watch it:** point an uptime monitor at `https://push.example.com/health`.
  It answers 200 only while Apple accepts the key, which it asks every hour.
- **Logs:** `ssh root@SERVER 'cd /opt/jatayu-relay && docker compose logs relay'`.
- **Back up** only `/opt/jatayu-relay/.env`. Without its secret a new server
  works too, but no phone is pushed to until its app has been opened again.

The image also runs anywhere a container does (`PORT` is honoured, as Cloud
Run wants). The limits are per copy, so run one.

### On Cloud Run

How the project's relay runs: `jatayu-relay` in project `jatayu-cloud`,
`us-central1`, at most one instance and none while idle (a pass is sealed, not
stored, so a cold start forgets nothing).

```sh
crates/jatayu-relay/deploy/cloud-run.sh PROJECT ~/AuthKey_ABCDE12345.p8   # first time
crates/jatayu-relay/deploy/cloud-run.sh PROJECT                           # update
```

It builds the image with Cloud Build from only what cargo reads, so it needs
no Docker; turns on Cloud Run, Cloud Build, Artifact Registry, Secret Manager
and Logging; and keeps the key and the relay's secret in Secret Manager as
`jatayu-relay-apns-key` and `jatayu-relay-secret` (made once and never
replaced: a new one stops every pass). The service runs as its own account,
`jatayu-relay@PROJECT.iam.gserviceaccount.com`, whose permissions are
`roles/secretmanager.secretAccessor` on those two secrets and, when Android
is set up, `roles/firebasecloudmessaging.admin` granted by `infra/firebase`.
The relay gets FCM's access token from the metadata server, so it needs no key
there. It is public (`allUsers` may invoke it), since phones register from
anywhere; the passes and the limits are what guard it. `REGION` picks another
region. For FCM, set `JATAYU_RELAY_FCM_PROJECT=PROJECT` on the deploy command.

- **Watch it:** an uptime check on `/health`, which answers 200 only while
  every configured push service accepts its key. With no instance running,
  the first request starts one and asks them then.
- **Logs:** `gcloud run services logs read jatayu-relay --region us-central1`.
  These are the relay's own lines, such as what it could not send. The request logs
  Cloud Run writes for every call are excluded from `_Default` by
  `cloud-run.sh` (the exclusion is `jatayu-relay-request-logs`).
- **Custom domain:** verify `getjatayu.app` once with
  `gcloud domains verify getjatayu.app`, then map the subdomain:

  ```sh
  gcloud beta run domain-mappings create --service jatayu-relay \
    --domain relay.getjatayu.app --region us-central1
  gcloud beta run domain-mappings describe --domain relay.getjatayu.app \
    --region us-central1
  ```

  Add the `resourceRecords` it prints at the registrar. For this subdomain
  that is a `CNAME` for host `relay` to `ghs.googlehosted.com`. If the
  domain has `CAA` records, authorize `pki.goog` and `letsencrypt.org`.

### Settings

`deploy.sh` writes these. They are read once, and a wrong one stops the start
with a sentence saying which.

| variable | |
|---|---|
| `JATAYU_RELAY_SECRET` | 64 hex digits that seal the passes: `openssl rand -hex 32` |
| `JATAYU_RELAY_APNS_KEY` | the `.p8` file's text, or the base64 inside it |
| `JATAYU_RELAY_APNS_KEY_ID`, `_TEAM_ID`, `_TOPIC` | which key, whose, and the app's bundle id |
| `JATAYU_RELAY_FCM_PROJECT` | the Firebase/GCP project id: turns on the `android` platform |
| `JATAYU_RELAY_FCM_CREDENTIALS` | a Firebase service account key's JSON text or path; unset uses the metadata server (Cloud Run) |
| `JATAYU_RELAY_BEHIND_PROXY` | `1` when a proxy writes `X-Forwarded-For` |
| `JATAYU_RELAY_LISTEN` | `0.0.0.0:8080` if not set |

The `ios` and `ios-voip` platforms share the Apple key and settings.
`android` is on only when `JATAYU_RELAY_FCM_PROJECT` is set.

## The protocol

JSON over HTTPS.

**`POST /v1/phones`**, by the phone: `{ platform, token, sandbox? }`.
`platform` is `ios` (the iPhone's alert pushes), `ios-voip` (its VoIP
pushes, the same hex token format) or `android` (an Android FCM registration
token: 1 to 4096 of `A-Z a-z 0-9 _ : -`). Answers `{ pass, expires }` (seconds
since 1970). The app asks again whenever its token changes, and now and then
as it opens.

**`POST /v1/push`**, by the computer, with `Authorization: Bearer <pass>`:

| field | |
|---|---|
| `sealed` | the notification, sealed for the phone; base64url without padding, at most 3,600 characters |
| `urgency` | `quiet`, `normal` (if left out) or `urgent` (through a Focus, where the person lets it) |
| `collapse` | a newer one with the same id replaces the older; 1-64 of `A-Z a-z 0-9 - _` |
| `ttl` | seconds to keep trying a phone that is off; a day if left out |

Answers `{ "sent": true }`: the push service took it, which is not yet the
phone having it.

**`GET /health`**: `{ ok, version, platforms: { ios: "ready",
"ios-voip": "ready", android: "ready" } }`, with only the configured
platforms listed; each is also `checking`, `unreachable` or `refused`.

Anything else is `{ error, message }`:

| status | `error` | what the caller does |
|---|---|---|
| 400 | `invalid`, `unknown_platform` | nothing: a mistake in the caller |
| 401 | `bad_pass`, `expired_pass` | wait for the phone to register again; reach the person another way |
| 410 | `gone` | forget the phone: the app was removed |
| 413 | `too_large` | shorten it |
| 429 | `too_many` | wait `Retry-After` seconds |
| 502 | `platform_refused` | reach the person another way: the relay's setup is wrong |
| 503 | `platform_down` | try again after `Retry-After` seconds |

## The platforms

There are three, all behind the same passes, limits and protocol:

- **`ios`** (`src/platform/apple.rs`): alert pushes to the iPhone app's
  bundle id, with `apns-push-type: alert` and the notification service
  extension opening the sealed payload.
- **`ios-voip`** (`src/platform/apple.rs`, `AppleVoip`): PushKit pushes for
  a ringing call, from the same key and settings. It signs the same token,
  sends to topic `<bundle id>.voip` with `apns-push-type: voip` and
  `apns-priority: 10`, and its body is only `{"jatayu":{"sealed":…}}`, with no
  `aps` or collapse id. CallKit rings on the iPhone.
- **`android`** (`src/platform/google.rs`): FCM HTTP v1 data messages for
  Android, with `data = {"sealed": …}` and priority `HIGH` except for quiet
  notifications (`NORMAL`). It is on when `JATAYU_RELAY_FCM_PROJECT` is set.
  With `JATAYU_RELAY_FCM_CREDENTIALS` it signs a service-account JWT and trades
  it for an access token, cached until five minutes before it expires; without
  them, as on Cloud Run, it reads the token from the metadata server. Make the
  Firebase app and grant the relay's service account its FCM role with
  `infra/firebase`.

A new platform is another implementation of `Platform` (its name, token
shape, send, and key check) made in `src/config.rs` when its settings are
there, and passed through `compose.yaml` and `deploy.sh`. The passes, limits,
protocol and every phone already registered stay as they are.
`another_platform_works_beside_apple_with_the_same_protocol` (`tests/relay.rs`)
holds that.
