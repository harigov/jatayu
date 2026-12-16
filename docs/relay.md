# The push relay

Apple takes a notification for the phone app only from the app's developer.
A person's computer cannot push to their phone by itself, and the developer's
key cannot be shipped inside an open-source app. So the project runs one small
server that holds the key and passes notifications on:

```text
the person's computer -> relay -> Apple -> their phone
```

It is `crates/jatayu-relay`: one program, no database, and nothing of the rest
of Jatayu in it.

**The address is built in.** Put `https://push.example.com` in
`crates/jatayu-service/push-relay.txt` and commit it: every app and server
built after that uses the relay. While the file is empty, as now, the iPhone
app is pushed to with a key of the person's own
(`docs/mobile.md`), which also stays for people who build the app themselves,
under an id of their own: the relay pushes to one app, `relay::APP`.

On the phone, the app makes a key pair and registers; the computer seals for
that key and sends (`jatayu_service::push::relay`); and the notification
service extension, `app.jatayu.Jatayu.NotificationService`, opens what
arrives (`crates/jatayu-phone/ios/Sources/Sealed.swift`, which
`scripts/check-sealed.sh` checks against RFC 8291's example).

## What it knows

- **Not what a notification says.** The computer seals it for the phone. A
  push with readable words in a field of its own is refused. Apple shows
  "You have a new notification." unless the phone opens the sealed one.
- **It does see** the phone's push address, the address of the computer that
  sends, when, how big, how urgent, and the `collapse` id, which a computer
  must therefore hash rather than name things in.
- **It keeps and logs none of that.** A phone's address is inside its *pass*,
  sealed with the relay's secret, and the computer sends the pass with every
  push. Rate limits are counted in memory.
- **Who may register:** anybody who knows a phone's push token, which is the
  app on that phone. Apple's App Attest could prove it is the real app; it is
  not checked, since a pass lets its holder send only a notification the phone
  cannot open.

A stolen pass can make a phone show the fixed sentence, at most 60 at once and
then two a minute, until it expires (180 days).

## Deploy it

You need a server (the smallest there is: 1 GB is plenty), a name that points
at it, and Apple's push key (`.p8`, for **Sandbox & Production**).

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

### Cloud Run

`deploy/cloudrun/` has Terraform for a Cloud Run service, Artifact Registry,
the secrets, and keyless GitHub Actions access through Workload Identity
Federation. `.github/workflows/relay.yml` only trusts that identity from
`main`. The workflow builds and pushes the image and applies the Terraform on
every push to `main` that touches the relay, or when run by hand on `main`.

One-time setup, from `crates/jatayu-relay/deploy/cloudrun/`:

1. Enable billing on the project, then make the state bucket:

   ```sh
   gcloud storage buckets create gs://personal-cloud-371006-jatayu-relay-tfstate \
     --project=personal-cloud-371006 --location=us-central1 --uniform-bucket-level-access
   gcloud storage buckets update gs://personal-cloud-371006-jatayu-relay-tfstate --versioning
   ```

2. Apply the bootstrap resources locally, with the key id from
   `AuthKey_KEYID.p8`. Leave `image` empty so no Cloud Run service is made yet:

   ```sh
   gcloud auth application-default login
   terraform init
   terraform apply -var="apns_key_id=KEYID"
   ```

3. Put the secrets in Secret Manager. The relay secret is 64 hex digits and
   must not change once phones have passes:

   ```sh
   openssl rand -hex 32 | tr -d '\n' | \
     gcloud secrets versions add jatayu-relay-secret --project=personal-cloud-371006 --data-file=-
   gcloud secrets versions add jatayu-relay-apns-key \
     --project=personal-cloud-371006 --data-file=AuthKey_KEYID.p8
   ```

4. Set the repository variables the workflow reads:

   ```sh
   gh variable set GCP_WORKLOAD_IDENTITY_PROVIDER --body "$(terraform output -raw workload_identity_provider)"
   gh variable set GCP_DEPLOYER_SERVICE_ACCOUNT --body "$(terraform output -raw deployer_service_account)"
   gh variable set APNS_KEY_ID --body "KEYID"
   ```

5. Run the **Relay** workflow. It creates the Cloud Run service, waits for
   `/health`, and prints its URL. Put that URL in
   `crates/jatayu-service/push-relay.txt`.

`RELAY_MIN_INSTANCES` can be set to `1` to keep one instance warm; it defaults
to `0`, where cold starts are a second or two and the free tier covers it.
The service is capped at one instance because rate limits live in memory.

### Settings

`deploy.sh` writes these. They are read once, and a wrong one stops the start
with a sentence saying which.

| variable | |
|---|---|
| `JATAYU_RELAY_SECRET` | 64 hex digits that seal the passes: `openssl rand -hex 32` |
| `JATAYU_RELAY_APNS_KEY` | the `.p8` file's text, or the base64 inside it |
| `JATAYU_RELAY_APNS_KEY_ID`, `_TEAM_ID`, `_TOPIC` | which key, whose, and the app's bundle id |
| `JATAYU_RELAY_BEHIND_PROXY` | `1` when a proxy writes `X-Forwarded-For` |
| `JATAYU_RELAY_LISTEN` | `0.0.0.0:8080` if not set |

## The protocol

JSON over HTTPS.

**`POST /v1/phones`**, by the phone: `{ platform, token, sandbox? }`.
`platform` is `ios`. Answers `{ pass, expires }` (seconds since 1970). The app
asks again whenever its token changes, and now and then as it opens.

**`POST /v1/push`**, by the computer, with `Authorization: Bearer <pass>`:

| field | |
|---|---|
| `sealed` | the notification, sealed for the phone; base64url without padding, at most 3,600 characters |
| `urgency` | `quiet`, `normal` (if left out) or `urgent` (through a Focus, where the person lets it) |
| `collapse` | a newer one with the same id replaces the older; 1-64 of `A-Z a-z 0-9 - _` |
| `ttl` | seconds to keep trying a phone that is off; a day if left out |

Answers `{ "sent": true }`: Apple took it, which is not yet the phone having it.

**`GET /health`**: `{ ok, version, platforms: { ios: "ready" } }`; also
`checking`, `unreachable` and `refused`.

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

## Adding a platform

Android, through Google's FCM, say:

1. `src/platform/google.rs`: implement `Platform` -- its name, what its tokens
   look like, how to send, and how to ask whether the key is accepted.
2. `src/config.rs`: make it when its settings are there.
3. `compose.yaml` and `deploy.sh`: pass its settings on.

The passes, limits, protocol and every phone already registered stay as they
are. `another_platform_works_beside_apple_with_the_same_protocol`
(`tests/relay.rs`) holds that.
