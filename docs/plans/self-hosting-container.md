# Self-hosting in a container

A Jatayu server for a household, started with `docker compose up`, set up and
administered from a page in a browser, and used from the desktop and phone
apps. The page is the Settings → Server page the desktop app already has,
from the same `ui/` build, not a second interface.

**Status: built (Dec 15, 2026), phone sign-in untested on real phones.**
`admin_prompt` stays in the desktop shell: the browser re-asks for the
passphrase for every operation whose `AdminOp::confirm()` is set.

## What was decided, and why

- **Every container is a household server.** One person is a household of
  one. There is one setup to build and test, and household mode
  (`jatayu serve --multi-user`, [`multi-user.md`](multi-user.md)) already
  has what a server away from its people needs: each person's own time zone,
  vaults that reopen when a person's device sends its key back after a
  restart, files always sealed, outbound connections held to public
  addresses, and backups the administrator can restore but not read.
  `jatayu serve` for one vault, outside a container, does not change.
- **The browser page is the Server page.** `ServerPanel.svelte` and the
  `Admin*.svelte` sections it draws are mounted on their own, from the same
  build. They never call a vault's own door (`admin.test.mjs` reads the
  sources to check), so showing them in a browser shows nobody's data. What
  is new for the browser is an administrator's sign-in, a first-run screen
  and a transport for `admin.adminCall`. Nobody's vault is served to a
  browser by this: people connect an app. Web access over Tailscale
  ([`web-access.md`](web-access.md)) stays as it is, an option outside the
  container.
- **One port.** The page is answered on 7397, beside the API, over the
  server's own certificate. Clients pin its fingerprint, and its names are
  fixed (`tls::local_names`), so a container that gets a new internal
  address on restart does not unpair anybody. A browser warns about the
  certificate on its first visit; behind a reverse proxy with a real
  certificate, `--no-tls` avoids that.
- **The address in links is the one the administrator used.** Inside a
  container the server sees only Docker's internal address, which no phone
  can dial. The address the first-run page was opened at becomes the
  server's public address (a setting, changeable on the page), and every
  invitation and pairing link uses it.
- **A one-time setup code claims a new server.** Printed to the container's
  log at the first start, and asked for before the first-run screen, so a
  stranger who finds the page first cannot make themselves administrator.
- **Signing in to Google, Microsoft or any connector over OAuth: the device
  in the person's hand catches the answer, and the server finishes it.** The
  app binds a port on its own `127.0.0.1`, asks the server to begin the
  sign-in with that as the return address, shows the provider's page, and
  hands the code it gets back to the server. The server keeps the PKCE
  verifier and the client secret and does the exchange, so the device never
  holds a token or the household's client secret, and a code seen on the
  device is useless without the verifier. One way for mail and calendar
  accounts and for connectors, on the desktop, the iPhone and Android, and
  for a vault on the same machine or a server elsewhere. This replaces the
  household server's own callback for apps; that callback stays for
  browsers on the tailnet.
- **One Google and one Microsoft registration per household.** Google's
  "Desktop app" type and Microsoft's "Mobile and desktop applications" type
  accept a loopback return address on any port, so the same registration
  serves every device. The administrator enters it once; it is sealed in the
  system vault. A person may still use a registration of their own.
- **Postgres is an option; SQLite is the default.** One database, a schema
  per person. The database's address is the server's (a Docker secret, read
  through `JATAYU_DATABASE_URL`), never sealed into a person's vault: sealed
  under each person's key, it could not be changed by the administrator
  when the database's password is. People never choose a database: on a
  shared server, an address a person typed would let them point the server
  at machines on its network.
- **A Postgres person's backup runs Postgres's own `pg_dump`.** Inside the
  household backup, beside that person's header, attachments and files: one
  backup, one destination, encrypted with the household backup key, shown on
  the Server page, restorable one person at a time. A server setting, "the
  database is backed up elsewhere", skips the dump for a database that has
  backups of its own (Supabase, RDS) and still backs up the rest. A database
  backup alone is never enough: each header holds its person's wrapped key,
  and attachments and files are on the volume.
- **The volume is still needed with Postgres.** Headers, the search and mail
  indexes, attachments, the Files folder, the system vault and the server's
  own state all stay on disk. One server per database, enforced by a lock in
  the database.

### What the image carries, and what it leaves out

The image is self-contained: Chromium with fonts (the assistant's browser,
and what prints PDFs and drawings), the local models (`--features
decisions`, with the Vulkan loader and Mesa's drivers), Node and uv, and
`pg_dump`. A container is a household server, which refuses connections that
start a program, so nothing there runs them for a connection. It is built on
Debian trixie, because the picture engine the server downloads needs a newer C
library than bookworm's. `XDG_DATA_HOME` points at the volume, so downloaded models survive
an update.

Chromium's sandbox makes user, PID and network namespaces, which Docker's
default seccomp profile refuses, and it is never run without the sandbox.
`docker/chromium-seccomp.json` is Docker's default profile plus `clone` and
`unshare`, and `compose.yaml` uses it. Without it, the browser and PDFs say
they are unavailable.

Left out:

- **arm64.** The pinned sherpa-onnx archive is x64 only
  (`scripts/sherpa-archives.sh`).
- **Being found on the local network.** mDNS does not cross Docker's
  bridge network. Links and QR codes work; `network_mode: host` is the
  workaround for anyone who wants discovery.

## How it fits together

```yaml
services:
  jatayu:
    image: ghcr.io/<owner>/jatayu-server:<version>
    ports: ["7397:7397"]
    volumes: ["jatayu:/srv/jatayu"]
    tmpfs: ["/run/jatayu"]          # --runtime: scratch in memory
    environment:
      CREDENTIALS_DIRECTORY: /run/secrets
    # secrets: [jatayu-system-key]  # once the key is exported: opens the
    #                               # system vault at boot
  postgres:                         # only with --profile postgres
    image: postgres:17
    profiles: ["postgres"]
    volumes: ["postgres:/var/lib/postgresql/data"]
    secrets: [postgres-password]
```

- The image runs `jatayu --root /srv/jatayu --runtime /run/jatayu serve
  --multi-user` as a user that is not root.
- The system vault already opens at boot from
  `$CREDENTIALS_DIRECTORY/jatayu-system-key` (`SystemVault::unlock_from_credential`),
  and Docker mounts secrets at `/run/secrets/<name>`, so a Docker secret of
  that name works without new code. Without it, shared models and backups
  wait after a restart until the administrator signs in to the page, which
  unlocks the system vault. A Docker secret is a plain file on the host: the
  page says so.
- Postgres on the compose network is reached with `sslmode=disable`, which
  the driver honours. A database on another machine must use TLS.
- A health check asks `/v1/hello`, over https and, when that fails, over
  http, so a server run with `--no-tls` is healthy too.

### Behind a reverse proxy

A proxy that holds a real certificate sits in front of a server run with
`--no-tls`, and the port is published to the proxy's machine alone
(`127.0.0.1:7397:7397`).

- **Whose address counts.** `--trusted-proxy ADDR[,ADDR]`
  (`JATAYU_TRUSTED_PROXY`) names the addresses the proxy calls from. From
  those, and only those, the address a throttle counts against is the last one
  in `X-Forwarded-For`. It is off unless set. The routes of browser access
  refuse a proxied request whatever it says.
- **The throttles.** The passphrase page counts its own wrong passphrases,
  apart from tokens, and a valid administrator's token is admitted while its
  address is held: only failures count.
- **Links.** With `--no-tls` and no port in the public address, invitation and
  pairing links and the page's own address use https on 443, which is where
  the proxy answers.

A trusted proxy is named by address, not by range: it is one machine.

## Pieces

| Piece | Where | New or reused |
|---|---|---|
| Starting with no system vault, the setup code, the public address | `jatayu-cli/src/serve_multi.rs` | New: a server with no system vault now starts and waits to be set up |
| The page's files on 7397 | `jatayu-server/src/routes.rs`, `web::Assets` | Reused: the assets type web access serves |
| The administrator's browser sign-in | `jatayu-server/src/admin.rs` | New: a session from the setup code, then from the administrator's passphrase, proved against the system vault through the same one-at-a-time gate and lockout as `unlock`. Cookie and CSRF header as web access's |
| One admin route for the browser | `POST /v1/admin/op` | New: takes an `AdminOp` and dispatches it through `AdminOp::route` in process, so the closed set of operations is the same one the desktop shell sends and nothing is copied to TypeScript |
| Asking before the operations that matter | `jatayu-app/src/guard/desktop.rs` `admin_prompt` | Moved to `jatayu-server` so both ask about the same operations. The desktop raises its own dialog; the browser asks for the passphrase again, since a page cannot raise a dialog its own script cannot click |
| `admin.adminCall` in a browser | `ui/src/lib/admin.svelte.ts`, `ui/src/lib/admin.ts` (`adminVisible`) | New transport, same store and components |
| First run | `ui/src/components/` | New screen: setup code, administrator's passphrase (`SystemVault::create`), backup key (what `jatayu admin backup-key init` does, its code shown once), the first invitation |
| New Server page sections | `ui/src/components/Admin*.svelte`, `jatayu-server/src/admin/` | New: backup key, server address, sign-in registrations, allowed home-network addresses, database. They appear in the desktop app's Server page too |
| Addresses on the home network a household may reach (an Ollama beside the server, a Nextcloud) | `jatayu-service/src/http.rs` and every place that consults `names_private_host` (`llm.rs`, `imap.rs`, `smtp.rs`, `accountcal/caldav.rs`, `connections`) | New: an administrator's list, consulted by the existing checks |
| Sign-in caught by the device | `jatayu-service/src/signin.rs`, `connections/signin.rs`, `domains/signin.rs`, `domains/connections.rs` | Mostly reused: `Waiter::Delivered` and `Awaiting` already take a code handed in from outside. New: `begin_*` take the device's return address (loopback only, anything else refused), and a command hands the code over |
| The desktop's half | `jatayu-app` | Reused: `jatayu_mail::oauth::Loopback`, the system browser. One path whether the vault is in the process or on a server |
| The iPhone's half | `jatayu-phone/ios` | New: the provider's page in `ASWebAuthenticationSession`, which keeps the app running (iOS suspends an app sent to Safari within seconds) and shares Safari's sign-ins. The loopback answers with a redirect to a custom scheme the session closes on |
| Android's half | `jatayu-phone/android` | New: a Custom Tab, and a foreground notification while waiting, since Android freezes cached apps after about ten seconds. The app comes back to the front when the code arrives |
| Paste the address | `ui/src/lib/accounts.svelte.ts`, connections | New fallback: when nothing can catch the answer (a browser, a failed sheet), the person pastes the address the provider sent them to |
| The household's registrations | system vault, `jatayu-server/src/admin/` | New: sealed in the system vault, used for a person's sign-in when they did not bring their own. The device never sees the secret |
| A person's vault on Postgres | `serve_multi.rs` enrolment (now `DEFAULT_BACKEND`), `jatayu-store-postgres` | Reused backend and its `schema` setting; enrolment chooses the server's backend and a schema named for the person's id |
| One server per database | `jatayu-store-postgres` | New: an advisory lock per schema, held by the writer |
| Backing up a Postgres person | `jatayu-service/src/backup/keyless.rs` (`supports_at_rest`, `NO_AT_REST_COPY`), `jatayu-core/src/vault/backup.rs` (`stage_at_rest`) | Changed: instead of refusing the person, stage their header, attachments and files, and `pg_dump --format=custom --schema=<theirs>` (password through the environment, never the command line). The "backed up elsewhere" setting leaves the dump out |
| Restoring onto Postgres | `admin restore-user`, `admin restore-server` | Changed: the dump goes back with `pg_restore --clean` into the person's schema |
| Image, compose file, publishing | `Dockerfile`, `compose.yaml`, `.github/workflows/release.yml` | New: built and pushed to GHCR with each release, `pg_dump` from the newest Postgres client inside (it must be at least as new as the server) |

## Phases

0. **Try the phone sign-in on real phones.** A test build in which the
   iPhone app opens Google's page in `ASWebAuthenticationSession` and
   catches the code on its own `127.0.0.1`, and Android does the same in a
   Custom Tab, for Google and Microsoft with Desktop-type registrations.
   Google forbids loopback return addresses for its iOS and Android
   registration types, not for Desktop, so it should work; if it does not,
   phones need a registration of their own for Google, and this plan
   changes before anything else is built.
1. **The server in a container.** The image, the compose file, a server
   that starts with no system vault and prints a setup code, the public
   address, the health check, publishing with releases.
2. **The page.** Its files on 7397, the administrator's sign-in,
   `POST /v1/admin/op`, the passphrase asked again for the operations that
   matter, the first-run screen, the new sections.
3. **Signing in from any device.** The server's half for accounts and
   connectors, the desktop's, the iPhone's, Android's, pasting the address,
   the household's registrations.
4. **Postgres.** Enrolment on the server's backend, the address kept by the
   server, the lock, backups with `pg_dump` and the "backed up elsewhere"
   setting, restores, and the household tests run against Postgres in CI
   (the backend has been tried out but never relied on).
5. **The README's self-hosting section** gets the container first.

## Rules every change keeps

- A personal installation, and `jatayu serve` outside a container, run
  exactly the code they ran before.
- No wire shape changes for an existing client: new fields are
  `#[serde(default)]`, and `PROTOCOL` is not bumped.
- The page never reaches inside a vault. The test that reads `admin.rs` and
  the admin components keeps passing, and covers the browser transport too.
- No unattended keys for people: after a restart each person's vault waits
  for their own device, as it does now.
- The gates on host paths (`import_files`, the files folder, stdio
  connections) are not widened.
- A device's return address for a sign-in is accepted only on loopback.

## Risks

- **Google and a phone's browser** (phase 0).
- **Android stopping the app mid-sign-in** despite the notification: tried
  on a real phone in phase 0.
- **The certificate warning** on the first visit to the page, unless a
  reverse proxy holds a real certificate.
- **Postgres as a household's store** has never been relied on; phase 4's
  CI runs are the guard.
- **`pg_dump` older than the database** fails; the image carries the newest
  client and the Server page shows the error.
