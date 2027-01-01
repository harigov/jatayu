# Jatayu

**A private assistant for everything you do.**

https://github.com/user-attachments/assets/a8d50b7c-cfbe-44e7-a051-aed9b2603351

<p align="center">
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_aarch64.dmg"><img src="docs/assets/download-macos.svg" alt="Download for macOS (.dmg)" height="60"></a>
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x64-setup.exe"><img src="docs/assets/download-windows.svg" alt="Download for Windows (.exe)" height="60"></a>
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_amd64.deb"><img src="docs/assets/download-linux.svg" alt="Download for Linux (.deb)" height="60"></a>
</p>
<p align="center"><sub>
  macOS 12+ on Apple silicon · Windows x64 (alpha), also as an
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x64_en-US.msi">.msi</a> ·
  Linux x86_64 with glibc 2.38+, also as an
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x86_64.rpm">.rpm</a> or
  <a href="https://github.com/harigov/jatayu/releases/latest/download/Jatayu_amd64.AppImage">AppImage</a><br>
  Free and open source · <a href="#install-a-release">Opening it the first time</a> ·
  <a href="https://github.com/harigov/jatayu/releases">All releases</a>
</sub></p>

*The launch film (3:24): a week with Sam Weatherby, an illustrator in Lisbon, on
every screen they have. Jatayu plans their week, answers questions about a
podcast on the phone, a web page in the browser and a novel on the iPad, goes
through a workout with them, answers from its own keyboard in another app,
remembers what to raise in a meeting, and calls them on a walk.*

## Overview

Jatayu keeps your journal, notes, tasks, mail, calendar, library, feeds,
money, screen time, files, health and practice in one place, on your own
computer. An assistant works across all of it: in every app it opens beside
what you are looking at, and it writes morning, evening and weekly briefs. It
is a desktop app for macOS, Windows (alpha) and Linux, built from a Rust core, a
[Tauri 2](https://tauri.app) shell and a Svelte interface.

- **Private and encrypted.** The vault is sealed under a key that only your
  password unlocks. The Files folder stays an ordinary folder that your other
  apps can use, and you choose what in it to encrypt. There is no telemetry and
  no analytics.
- **Fully local, if you want it.** The assistant uses the model provider you
  choose, or models running on your own machine, speech and voice included.
- **Yours to take elsewhere.** Most of what you keep exports to Markdown,
  iCalendar, CSV and OPML.
- **Free and open source,** under the [MIT licence](#licence).

> **Status: beta.** Expect rough edges, and expect things to change between
> releases. **Back up your vault**
> before you rely on it, with Settings → Backup (see
> [Backups and restore](#backups-and-restore)). The Windows app is alpha, and
> the iPhone and Android apps are coming soon.

This README is for people who want to **self-host** Jatayu or **work on it**.
If you only want to use it, start with the project website (its source is in
[`site/`](site/)). For *why* things are built the way they are, read
[`docs/design.md`](docs/design.md) and the per-feature notes in
[`docs/plans/`](docs/plans/). Jatayu is MIT-licensed: see [Licence](#licence).
The project's [privacy policy](https://getjatayu.app/privacy/) and
[terms](https://getjatayu.app/terms/) are on the website.

**Words used here:**

- **Vault:** the folder (or Postgres database) that holds your data behind one
  password.
- **Sealed:** encrypted under the vault's key (see
  [Network and privacy](#network-and-privacy)).
- **Sorting model:** a model that does not write. It is shown a message and
  your mail categories and picks one. It runs on this computer or at a
  provider.
- **Tailnet:** the devices on your Tailscale network.
- **Household server:** one `jatayu serve --multi-user` holding several
  people's private vaults.

**Contents:** [Overview](#overview) · [What's in it](#whats-in-it) ·
[Install a release](#install-a-release) · [First run](#first-run) ·
[Where your data lives](#where-your-data-lives) ·
[Updating and uninstalling](#updating-and-uninstalling) ·
[Self-hosting](#self-hosting) (with
[a home server and laptop, step by step](#home-server-and-laptop-step-by-step)) ·
[Configuring and operating](#configuring-and-operating) (AI models, phone
notifications and email, MCP, backups, privacy,
[ports and environment variables](#ports-and-environment-variables)) ·
[Building](#building) · [Contributing](#contributing) ·
[Project layout](#project-layout)

## What's in it

Fourteen apps share one vault, one password and one lock. They are listed here
in the order the app bar shows them. An app is hidden when the vault's storage
backend cannot hold its data, and any app except Journal can be switched off
for a vault.

| App | What it does |
|---|---|
| Home | A page of cards you pick from every app: priorities, tasks for today, where the week went, mail to follow up, money this month, health today and more, and cards you make yourself |
| Notes | Named notes with tags and pins. They export as Markdown with YAML front matter, which drops into Obsidian |
| Tasks | Projects, tasks and subtasks, as a list or a board by status (Backlog, To do, Doing, Blocked, Done, plus Canceled once a task is canceled). Capture takes one line: `Book the flights #travel !high ~1h30 @fri @16:30` |
| Calendar | Day, week and month views of your own time blocks, read-only iCalendar subscriptions, and writable Google, Microsoft and CalDAV calendars |
| Library | Shelves whose kinds are data. New vaults start with Books, Movies, TV Shows, Music, Games, Articles, Podcasts, Audiobooks, Restaurants, Recipes, Drinks, Places and Contacts |
| Mail | IMAP/SMTP accounts with a unified inbox, a split inbox, sorting into categories, writing help, snooze and send later |
| Feed | RSS, Atom and JSON Feed, Hacker News, newsletters already in Mail, and podcasts with an Up Next queue and a player |
| Money | Accounts linked through Plaid with keys you bring, or kept by hand from OFX/QFX/CSV. It has budgets, cash flow and net worth. *Not yet tried against a real Plaid account* |
| Screen time | Which app or site had your attention, from this computer, a GNOME Shell extension, the browser extension and the phone |
| Files | A folder of ordinary files (`~/Jatayu` by default) with a sealed catalogue, and a reader for PDF, EPUB, Markdown, text and office files |
| Health | Activity, sleep, vitals, medications, meals, records and body composition (photo check-ins, body scan reports, healthy ranges and suggested targets), from the Jatayu phone app (with background uploads and Apple Health medications), an Apple export, or a FreeStyle Libre sensor through LibreLinkUp and LibreView. *Not yet tried against a real phone, export or sensor* |
| Practice | Cards to keep and cases to talk or write through, each held against a guide written beforehand. A strong model prepares them, a cheaper one plays the other side, and you have the last word on every mark. Code decides when a card comes back. *Not yet tried with the real models* |
| Journal | Rich-text entries with photos and video, in several journals, with tracker chips for habits, doses and mood |
| Assistant | One long chat. In every other app it opens as a rail beside the app and sees what is on screen |

**The assistant** is off until an Everyday model is set in Settings → Models
(see [AI models](#ai-models)). It is always called "Jatayu", because calling
it by name is trained on that word.

- **Tools.** About two hundred, across the apps. A message sent from the rail
  carries what is on screen: the open email, task or week.
- **Sessions.** A workout, a wind-down, rounds of focus or any list, gone
  through one step at a time (Ctrl+Shift+L). Jatayu keeps the place, the clock
  and the count, works out the next weight and the warm-up sets, times
  stretches, shows how an exercise is done, and shows the current step on a
  phone's lock screen. An iPhone saves the workout to Apple Health. *Not yet tried on a real phone*
- **Background work.** Routines, the morning, evening and weekly briefs, and
  background jobs (research, watching something for changes, a longer
  project) run in the background service, not in a window, and only while the
  vault is unlocked.
- **Off by default:** the nightly review (with weekly and monthly ones, which
  leave suggestions waiting for your yes), Talk to Jatayu from anywhere
  (Ctrl+Alt+A), calling it by name, web lookups and headless-browser control.
- **On by default:** writing help on selected text in any app
  (Ctrl+Alt+Space) and voice typing (Ctrl+Alt+M).
- **Documents.** The assistant writes Word, PowerPoint and Excel files (or
  their OpenDocument kin), PDFs, web pages and Markdown into Files, and
  changes them later. A PDF is printed by Chrome or Chromium, so one must be
  installed. Before rewriting a file made in another program, the assistant
  asks, because that file's own look is lost. The earlier version of a
  changed file always goes to Recently deleted.
- **Meeting notes** are desktop only. When a calendar call with other
  attendees starts, the app asks before recording. It transcribes locally or
  with your provider and deletes the audio once the note is written.
- **From elsewhere:** the iPhone and Android apps (coming soon), with notifications and
  voice calls ([From your phone and by email](#from-your-phone-and-by-email)),
  and MCP connections to services such as Slack, Linear or GitHub
  ([MCP](#mcp-agents-in-and-connections-out)).

Press `?` in any app for its keyboard shortcuts. All of them are defined in
`ui/src/lib/shell/shortcuts.svelte.ts`.

## Install a release

These links always download from the newest release. Older builds are on the
[Releases page](https://github.com/harigov/jatayu/releases). Releases are built
by hand; the version is in each release's title.

| Platform | Download | Notes |
|---|---|---|
| macOS 12 or later, **Apple silicon only** | [`.dmg`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_aarch64.dmg) | No Intel build |
| Windows (alpha), **x64 only** | [`-setup.exe`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x64-setup.exe) · [`.msi`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x64_en-US.msi) | Downloads WebView2 during install if it is missing |
| Linux, **x86_64 only**, glibc 2.38 or newer (Ubuntu 24.04, Debian 13, Fedora 39 or newer) | [`.deb`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_amd64.deb) · [`.rpm`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_x86_64.rpm) · [`.AppImage`](https://github.com/harigov/jatayu/releases/latest/download/Jatayu_amd64.AppImage) | Needs the runtime libraries below |

Each release carries every installer twice, with the same bytes: under the
name these links use, and under a name with the version in it. If a link
fails, take the installer from the Releases page or build from source (see
[Building](#building)).

There are no ARM builds for Linux or Windows, and the phone apps are coming
soon: they are not released yet (see [Phones](#phones)). On Linux, the `.deb` depends on
`libwebkit2gtk-4.1-0`, `libgtk-3-0`, `libayatana-appindicator3-1`,
`libvulkan1`, PipeWire (`libpipewire-0.3-0`) and ALSA (`libasound2`). The
`.rpm` depends on `webkit2gtk4.1`, `gtk3`, `vulkan-loader`, `pipewire-libs`
and `alsa-lib`.

**Check the download.** Every release carries
[`SHA256SUMS.txt`](https://github.com/harigov/jatayu/releases/latest/download/SHA256SUMS.txt) and a GitHub
build attestation for each file. The attestation is the check that still means
something if the release page itself were tampered with.

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify <file> --repo <owner>/<repo>   # the repository the release belongs to
```

**Open it for the first time.**

- **macOS.** Drag Jatayu to Applications and open it from there. From
  1.0.0-alpha.4 on it is signed and notarised. An earlier build is not: if it
  is refused, allow it under System Settings → Privacy & Security → **Open
  Anyway**.
- **Windows.** The installers are not signed, so SmartScreen warns about an
  unknown publisher. Choose **More info**, then **Run anyway**.
- **Linux.** Use one of these:

  ```sh
  sudo apt install ./Jatayu*.deb            # Debian, Ubuntu
  sudo dnf install ./Jatayu*.rpm            # Fedora
  chmod +x Jatayu*.AppImage && ./Jatayu*.AppImage
  ```

**Browser extension.** For Chrome, Edge and Brave, get it and connect it from
Settings → Connections → Browser; it then updates with the app. Releases also
carry it for Firefox and Safari.
[`extensions/browser/README.md`](extensions/browser/README.md) says how to load
each one.

## First run

Setup takes about ten minutes, and every step but the password can be left for
later. It asks for:

1. **A password** of at least 8 characters. Nobody can reset it, so a
   **recovery code** comes next: the only other way in. **Storage options**
   there choose Postgres instead of the default SQLite folder, or turn
   encryption off after a confirmation.
2. **What to call you**, and your town, for the weather and travel times.
3. **Which apps** you want. The rest can be turned on later.
4. **Your mail and calendar**, by address. Gmail, iCloud, Yahoo and Fastmail use
   an app password, and setup says how to make one. Microsoft accounts need an
   app registration of your own first, so they can wait.
5. **An AI provider**, or a model on this computer through Ollama. Then, if there
   is mail, whether Jatayu may work with it.
6. **When your morning brief should be ready**, and **what matters to you** now.

What was skipped, and a few things worth doing in the first week, wait on Home
under **Get more from Jatayu**. Settings → General → **Set up again** goes
through setup once more without removing anything.

To use a Jatayu that is already set up, choose **I already use Jatayu** on the
first screen. A phone can connect to a computer, or keep a vault of its own.
A household server, where each person has a private vault, is set up from
Settings → Devices.

Press **?** at the top right of any screen for help with it. The same pages are
in [`ui/src/help/`](ui/src/help), and the assistant answers from them.

On macOS, the app asks for microphone and system-audio permission the first
time you use meeting notes or voice.

**Locks and background work.** There are two locks. The **screen lock** hides
Jatayu's windows, after 15 minutes by default (Ctrl/Cmd L locks now). The **vault
lock** forgets the key. Its timer defaults to never, and quitting always
forgets the key. Background work (routines, jobs, mail sync) runs only
while the vault is unlocked, so a vault lock stops it until somebody unlocks
again. Closing the window hides it while the tray icon is showing (the
default) or an app is open in a window of its own; quit from the tray. On Linux
and Windows an app can have its own icon among your applications, still one
Jatayu and one lock. **Start Jatayu when you sign in**, under Settings
→ General and off by default, starts it in the tray with no window. Opening
a vault at boot without a password is opt-in, and keeps the key in the OS
keychain. On Linux, the tray icon needs a StatusNotifier host (on GNOME, the
AppIndicator extension).

## Where your data lives

| | Linux | macOS | Windows |
|---|---|---|---|
| **Data folder:** the default vault, and downloaded models in `models/` | `$XDG_DATA_HOME/jatayu` (`~/.local/share/jatayu`) | `~/Library/Application Support/app.Jatayu-Vault.Jatayu` | `%APPDATA%\Jatayu Vault\Jatayu\data` |
| **Settings folder:** this computer's settings | `$XDG_CONFIG_HOME/jatayu` (`~/.config/jatayu`) | the same folder as the data folder | `%APPDATA%\Jatayu Vault\Jatayu\config` |
| **Cache:** decrypted copies of open files, upload staging, the document index (sealed) and other scratch | `$XDG_CACHE_HOME/jatayu-*` (`~/.cache/jatayu-*`) | `~/Library/Caches/jatayu-*` | `%LOCALAPPDATA%\jatayu-*` |

- **The settings folder** holds `last-vault` (the path of the vault to open),
  the mail search index, the server's certificate and key, `devices.json`,
  `server.json`, `mcp.json`, `web.json`, `remotes.json` and per-machine
  settings. On Linux and Windows it is a folder of its own. On
  macOS the platform gives it the same Application Support folder as the
  default vault, so these files sit beside the vault's.
- **The Files folder** (`~/Jatayu` unless you chose another) holds plain files
  outside the vault.
- **The OS keychain**, under the service name `app.jatayu.Jatayu`, holds
  auto-unlock keys and the tokens for servers this copy has paired with.

The desktop app opens the vault named in `last-vault` if it still exists, or
else the default folder. The setup screen shows the path but does not let you
change it. The `jatayu` CLI uses the same vault as the app, unless
`--vault DIR` (`-C`) or `JATAYU_VAULT` names another.

## Updating and uninstalling

**Updating.** From 1.0.0-alpha.4 on, the desktop app looks for a new release
once a day and shows **Update** in its top bar when there is one. Nothing is
downloaded until you press **Update and restart** in Settings → General →
Updates. It then checks the download's signature, backs up your vault (if
backups are set up), installs, and opens again. A `.deb` or `.rpm` asks for
your computer's password on the way. A copy built from source is only told of
the release. Turn the daily look off in the same place.

To update an earlier version, or by hand, back up and install the new release
over the old one. A 1.0 vault is format 2, its database
records which schema version wrote it, and a build refuses a vault it does not
understand, so **downgrades are not supported**: an older build refuses a vault
a newer one has touched. A server you built is updated by rebuilding it: see
[Updating a server you built](#updating-a-server-you-built).

1.0 cannot open vaults or restore backups made before 1.0. Point new backups
at an empty place.

**Uninstalling.** Removing the package (apt, dnf, Windows Apps, or dragging
Jatayu.app to the Trash) leaves your data behind. To remove everything, also
delete the data folder, the settings folder and the `jatayu-*` cache folders
above; `~/Jatayu` if you set up Files; the keychain entries under
`app.jatayu.Jatayu`; and, if installed, the GNOME extension
`~/.local/share/gnome-shell/extensions/screentime@jatayu.app` and
`~/.config/jatayu/screentime-gnome.json`. For a locally built binary, run
`make undesktop-entry`.

## Self-hosting

### Self-hosting with Docker

The quickest way to run a server for yourself or a household: one container,
set up and administered from a page in a browser, used from the desktop and
phone apps. Every container is a [household server](#a-household-server) (one
person is a household of one). Design:
[`docs/plans/self-hosting-container.md`](docs/plans/self-hosting-container.md).

**You need** Docker with the Compose plugin on a linux/amd64 machine that your
devices can reach, and 7397 open to them.

```sh
git clone <repository URL> jatayu && cd jatayu     # for compose.yaml and docker/
docker compose up -d
docker compose logs jatayu                         # the one-time setup code
```

1. **First run.** Open `https://<host>:7397/`. The certificate is the
   server's own, so the browser warns once; accept it, or put [a reverse
   proxy](#behind-a-reverse-proxy) with a real certificate in front. Enter the
   setup code, choose an **administrator's passphrase** (it opens the system
   vault; there is no reset), and check the **public address**: the one phones
   and other computers use to reach the server. It defaults to the address you
   opened the page at, and every invitation uses it. Set `JATAYU_PUBLIC_ADDRESS` in `compose.yaml` to fix it up front.
2. **Make the backup key.** The page shows a code once. Write it down: backups
   do not start without it, and restoring needs it. Then choose where backups
   go, on the Server page or with
   `docker compose exec -it jatayu jatayu admin backup set --to DEST`
   (`--every-hours 1|6|24|168`, `--keep N`; `admin backup show` reads it back).
   A folder on the same disk protects nothing when the disk fails. For another
   disk, mount it at `/backups` as `compose.yaml` shows and use
   `--to /backups`. For a bucket, pass its keys in:
   `docker compose exec -it -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY jatayu jatayu admin backup set --to s3://bucket/jatayu`
   (`--region` or `--endpoint` if the bucket needs them). The keys are kept in
   the system vault.
3. **Invite people.** On the Server page, add a person. Each person joins from
   the app by opening the link or scanning the QR code, and chooses their own
   password.
4. **Google and Microsoft sign-in.** Create one OAuth client for the whole
   household: in Google Cloud, type **Desktop app**; in Microsoft Entra, an app
   registration with the platform **Mobile and desktop applications**. Paste the
   client id and secret on the Server page, under Sign-in. These types accept a
   return address on the loopback of any port, so the same registration works
   for every person's computer and phone. The device catches the provider's
   answer and hands it to the server, which holds the secret.
5. **Home network addresses.** The server reaches public addresses only. To let
   people use a model server or calendar on your network (an Ollama or
   Nextcloud beside it), list its address, range or name on the Server page.

**A model of your own on your network** may be reached over plain `http://`:
a private IP address, a name with no dot (a compose service, as in
`http://ollama:11434/v1`), or a name ending `.local`, `.lan`, `.home.arpa` or
`.internal`. It needs no key, and what is sent to it is not encrypted on the
way. `localhost` there means the container, not the machine it runs on.

Backups, restarts and updates behave as in [A household
server](#a-household-server); the administrator's `jatayu` commands run inside
the container, for example `docker compose exec jatayu jatayu users list`.

**Postgres instead of SQLite.**

```sh
mkdir -p secrets && openssl rand -hex 24 > secrets/postgres-password
echo "POSTGRES_PASSWORD=$(cat secrets/postgres-password)" > .env && chmod 600 .env
# in compose.yaml: uncomment JATAYU_DATABASE_URL under `environment:`
docker compose --profile postgres up -d
```

New people's vaults go in that database, one schema each; people already on
SQLite stay there. The volume is still needed: headers, indexes, attachments,
files and the system vault stay on disk. Backups include a `pg_dump` of each
person's schema, unless you set "the database is backed up elsewhere" on the
Server page (Supabase, RDS). The image carries Postgres 17's client; `pg_dump`
must be at least as new as the server, so use Postgres 17 or older. Reaching a
database on another machine needs TLS (drop `sslmode=disable`).

**Unlock at boot.** After a restart the system vault waits for the
administrator to sign in, and shared models and backups wait with it. To open
it by itself, save its key as a Docker secret named `jatayu-system-key`:

```sh
docker compose exec -it jatayu jatayu admin export-key > secrets/jatayu-system-key
chmod 600 secrets/jatayu-system-key
# in compose.yaml: uncomment `secrets: [jatayu-system-key]` and the secret at the bottom
docker compose up -d
```

A Docker secret is a plain file on the host: anyone who can read it can open
the system vault. People's own vaults still wait for their devices.

**Build the image yourself:** `docker build -t jatayu-server .` (and `build: .`
in `compose.yaml`). **Upgrade:** `docker compose pull && docker compose up -d`.
The apps [need not be updated at the same time](#updating-a-server-you-built).

#### Behind a reverse proxy

A proxy on the same machine can hold a real certificate and pass requests on.

1. In `compose.yaml`, publish to this machine only, with
   `ports: ["127.0.0.1:7397:7397"]` in place of the line there, and add
   `command: ["--no-tls"]`. The server then answers plain `http://`. Without
   Docker: `serve --multi-user --no-tls --listen 127.0.0.1`.
2. Point the proxy at `http://127.0.0.1:7397`. It must pass the `Host` header
   on unchanged, add the client to `X-Forwarded-For` and allow WebSockets.
   Caddy does all of that as it comes; in nginx, set them, turn
   `proxy_buffering` off and raise `client_max_body_size`.
3. Tell the server which address the proxy calls from, with
   `JATAYU_TRUSTED_PROXY` (or `--trusted-proxy`; several are separated by
   commas). For a proxy on the Docker host that is usually the network's
   gateway:
   `docker network inspect jatayu_default -f '{{(index .IPAM.Config 0).Gateway}}'`.
   Wrong passwords are then counted against each person's own address. Without
   it everybody shares the proxy's, and one person's mistakes make all of them
   wait. Name only a proxy you run: the server believes what it says about who
   is calling.
4. Set the public address (`JATAYU_PUBLIC_ADDRESS`, or the Server page) to the
   proxy's name. With no port, invitations use `https://` on 443.

The certificate must be publicly trusted, because links made this way pin
nothing. A device connected before the change pinned the server's own
certificate, so connect it again.

#### Restoring a server in Docker

On a new machine, or after the volume is lost. The volume must be empty: a
restore never writes over a server that is there. Stop the server, run the
restore in a one-off container on the same volume, then start again.

```sh
docker compose stop jatayu
docker compose run --rm \
  -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY \
  --entrypoint jatayu jatayu \
  admin restore-server --from s3://bucket/jatayu --into /srv/jatayu
docker compose up -d
```

It asks for the system vault's passphrase. Add `--region` or `--endpoint` if
your bucket needs them. For backups in a folder, leave out the two `-e`
options, add `-v /path/to/backups:/backups:ro` after `--rm` (user 10001 must be
able to read it) and use `--from /backups`. With Postgres, start the database
first (`docker compose --profile postgres up -d postgres`) and keep
`JATAYU_DATABASE_URL` set in `compose.yaml`. If the database already holds
people's tables, the restore stops and asks for `--replace-database` (dumps what
is there first) or `--keep-database`.

**What is in the image.** Everything the server runs beside itself:

- **Chromium**, for the assistant's browser and for printing PDFs and
  drawings, with fonts.
- **Local models** (`--features decisions`).
- **`pg_dump`**.

What the server downloads goes on the volume, under `machine/`, so an update
does not fetch it again. This covers models, voices and the picture engine.

**Chromium's sandbox.** Chromium is never run without its sandbox, and the
sandbox makes namespaces that Docker's default seccomp profile refuses.
`compose.yaml` runs the container with
[`docker/chromium-seccomp.json`](docker/chromium-seccomp.json), which is
Docker's default profile plus `clone` and `unshare`. Without that profile, the
browser and PDFs say they are unavailable and everything else works. With
`docker run`, add
`--security-opt seccomp=docker/chromium-seccomp.json --shm-size=512m`.

**Graphics cards.** Local models run on the processor unless the container is
given a card. For AMD or Intel, pass `/dev/dri` in. For NVIDIA, install
NVIDIA's container toolkit on the host. `compose.yaml` has both, commented
out.

**Left out:**

- **Connections that start a program** (`npx`, `uvx`). A container is a
  household server, which refuses them, whoever asks. Use a connection that
  goes over the network.
- **Browser access over Tailscale.** The container has no Tailscale and does
  not serve the app to browsers. The page on 7397 is for administration only.
- **arm64.** The pinned sherpa-onnx archive is x64 only.
- **Being found on the local network.** mDNS does not cross Docker's bridge.
  Links and QR codes work, or use `network_mode: host`.

### Choose a setup

| Setup | How | Listens on | Who can read the data |
|---|---|---|---|
| One desktop | Install and set up | loopback only | this computer |
| Desktop shared with your devices | Settings → Devices → Share on your network | `7397`, TLS | the desktop, which holds the key. Clients hold a device token and no data |
| Headless server, one vault | `jatayu serve` | `7397`, TLS | the server, while the vault is unlocked |
| Household server | `jatayu serve --multi-user --root DIR` (Unix only) | `7397`, TLS | each vault is sealed under its owner's key and opened only when that person signs in |

Any of these but the Docker image can also serve the interface to browsers on
your tailnet ([Browser access](#browser-access-over-tailscale)), and any vault can keep its
records on [Postgres](#a-vault-on-postgres). Phones are clients of a desktop
that shares its vault or of a server; they keep no copy.

A machine that serves a vault can read it, because it holds the key. A
Postgres host only ever sees ciphertext and the
[clear index columns](#network-and-privacy). Those are two different trust
models.

### Get the `jatayu` binary

The installers contain only the desktop app. The `jatayu` CLI, which is also
the server, must be built from source. It does not need the webview or the
audio headers:

```sh
git clone <repository URL> jatayu && cd jatayu
cargo build --release --locked -p jatayu-cli                       # target/release/jatayu
cargo build --release --locked -p jatayu-cli --features decisions  # adds local sorting models, Qwen3-ASR, Cohere Transcribe and the voices that run on llama.cpp
sudo install -m 755 target/release/jatayu /usr/local/bin/
```

- **Toolchain:** rustup (`rust-toolchain.toml` pins 1.99 and rustup installs
  it), a C/C++ compiler and CMake. On Linux, also `pkg-config` and
  `libdbus-1-dev` (the keychain support links libdbus). On Debian or Ubuntu:
  `sudo apt install git curl build-essential cmake pkg-config libdbus-1-dev`,
  plus `libclang-dev` for `--features decisions`.
- **`--features decisions`** builds llama.cpp from source, which on Linux also
  needs libclang (`libclang-dev`; Fedora `clang-devel`). The build downloads
  the Vulkan headers and the shader compiler it uses, each checked against a
  pinned SHA-256. Without it, a server sorts mail with a provider's model.
- **Downloads:** the build fetches a prebuilt sherpa-onnx library (about
  20 MB) for local speech, unless `SHERPA_ONNX_LIB_DIR` or
  `SHERPA_ONNX_ARCHIVE_DIR` is set. `scripts/sherpa-archives.sh` downloads the
  archive and checks it against a pinned SHA-256.
- **`--web`** needs the built interface, which takes Node 22.12 or newer:
  `npm --prefix ui ci && npm --prefix ui run build` writes `ui/dist`. `serve`
  looks for it in a `ui` folder beside the binary, then in the checkout it
  was built from. Once the binary lives elsewhere, pass
  `--web-ui /path/to/checkout/ui/dist` (or set `JATAYU_WEB_UI`).

`jatayu --help` lists every command, and `--help` on any one explains it. A
server operator mostly needs `init`, `serve`, `backend`, `backups`, `restore`,
`users` and `admin`. `jatayu do <tool> '<json>'` runs any assistant tool
without a model, and `jatayu do --list` lists them. While another process (the
app, or `serve`) holds a vault, the CLI opens it **read-only**: listing,
searching, exporting, `check` and `backup` still work.

### Home server and laptop, step by step

The common case: a Linux machine at home serves one vault, and your laptop
(and later your phone) connects to it.

1. **Build and install the binary** on the server
   ([above](#get-the-jatayu-binary)).
2. **Choose what the server starts with.** To bring a vault you already use,
   make a backup of it in the desktop app: Settings → Backup, **Back up now**.
   The destination travels with the vault and the server keeps using it, so a
   bucket is simplest. To start afresh, there is nothing to do yet: step 4
   makes the vault, and you set it up from the laptop once it is connected.
3. **Make a folder** owned by the account that will run the server (not
   root: the assistant's browser tool refuses to start as root):
   `sudo install -d -o "$USER" -m 700 /srv/jatayu`
4. **Put the vault there**, from the backup:
   `jatayu restore <backup> /srv/jatayu/vault --files-to /srv/jatayu/files`
   (`<backup>` is the bucket URL or a folder you copied across). Or make a new
   one: `jatayu --vault /srv/jatayu/vault init --name "Home"`.
5. **Open the firewall** for TCP 7397 (for example
   `sudo ufw allow 7397/tcp`). Being found on the local network also needs
   mDNS (UDP 5353).
6. **Pair the laptop.** Run `jatayu --vault /srv/jatayu/vault serve`, and in
   a second terminal `jatayu --vault /srv/jatayu/vault pair --desktop`. It
   prints a pairing link and a QR code, good once for five minutes.
   `--desktop` pairs the laptop as a computer of your own: after asking for the
   vault's password again, it can change where data is sent (model endpoints
   and keys, the backup destination, an account's server). A phone, paired
   without it, cannot. On the laptop, open the command palette, choose **Use a vault on another
   computer**, paste the link and enter the vault's password (on a fresh
   install, use the first screen's **Connect to an existing one**). The link
   alone adds nothing: the server checks the password before it adds the
   laptop. The first client to connect unlocks the vault. Stop the server
   with Ctrl-C.
7. **Run it as a service** ([below](#run-it-as-a-service)), so it comes back
   after a reboot. It comes back **locked**: the first client to connect
   unlocks it.
8. **Pair more devices** while it runs: `jatayu --vault /srv/jatayu/vault
   pair`, as the account running the service, prints a fresh link and QR
   code. Add `--desktop` for another computer of yours.

### Serve one vault

```sh
jatayu --vault /srv/jatayu/vault serve --pair   # prints a pairing link and a QR code
jatayu --vault /srv/jatayu/vault pair           # another link, from a server already running
```

| `serve` flag | Default | What it does |
|---|---|---|
| `--listen ADDR` | `0.0.0.0` | Address to answer on |
| `--port N` | `7397` | Port to answer on |
| `--pair` | off | Print a pairing link and a QR code. The code is good once, for five minutes |
| `--no-remote-unlock` | off | Refuse to unlock over the network. Give the password at start |
| `--no-tls` | off | TLS is terminated by a reverse proxy |
| `--mcp`, `--mcp-listen ADDR[:PORT]` | off | Also serve the MCP endpoint (see [MCP](#mcp-agents-in-and-connections-out)) |
| `--web`, `--web-ui DIR` | off | Also serve the interface to browsers on your tailnet |
| `--keychain` | off | Unlock with the key the desktop app stored for auto-unlock |
| `--multi-user` | off | Serve several people's vaults (needs `--root`) |

- **Unlocking.** The server starts **locked** unless `JATAYU_PASSWORD` (or
  `--password`) is set, and the first client to connect may unlock it.
  `--keychain` on a headless machine with no keychain warns and stays locked.
- **Pairing and TLS.** The server makes its own self-signed certificate, and
  the link carries its fingerprint, which the client pins:
  `jatayu://pair?host=HOST:7397&fp=<sha256>&code=<one-time>&name=<vault>`.
  Codes are 8 characters, and five failed attempts lock pairing for ten
  minutes. Device tokens are stored only as hashes and expire after 30 days
  unused.
- **Behind a reverse proxy,** use `--no-tls`. The link then pins nothing, and
  clients require HTTPS with a publicly trusted certificate, so the proxy must
  hold a real one. Give the address with its port:
  `jatayu pair --host box.example.com:443`.
- **What runs.** Everything a desktop would run in the background: routines,
  jobs, mail sync, and calendar and feed refreshes. They wait until the vault
  is unlocked.
- **Local socket.** On Unix, `serve` also opens an owner-only socket at
  `$XDG_RUNTIME_DIR/jatayu-<hash>/vault.sock` (or under the temp directory)
  and prints its path as "Local socket". The CLI's own commands do not use it
  yet; `curl` can (see [`docs/design.md`](docs/design.md)).
- **Stopping.** Ctrl-C and SIGTERM shut down in order: the server waits for a
  running routine (press Ctrl-C again to force), then flushes and locks.

### Run it as a service

No service unit ships with the repository. These are examples for systemd.
Set `User=` to the account that owns `/srv/jatayu`.

```ini
# /etc/systemd/system/jatayu.service -- one vault
[Unit]
Description=Jatayu
After=network-online.target
Wants=network-online.target

[Service]
User=you
ExecStart=/usr/local/bin/jatayu --vault /srv/jatayu/vault serve
Restart=on-failure
TimeoutStopSec=300

[Install]
WantedBy=multi-user.target
```

Start it with `sudo systemctl enable --now jatayu`, and read what it prints
with `journalctl -u jatayu`. `TimeoutStopSec` gives a running routine time to
finish on the way down.

For a household server, use this `[Service]` section instead:

```ini
[Service]
User=you
ExecStart=/usr/local/bin/jatayu --root /srv/jatayu --runtime /run/jatayu serve --multi-user
RuntimeDirectory=jatayu
RuntimeDirectoryMode=0700
LoadCredentialEncrypted=jatayu-system-key:/etc/credstore.encrypted/jatayu-system-key
Restart=on-failure
TimeoutStopSec=300
```

`RuntimeDirectory` makes `/run/jatayu` in memory while the service runs. The
`LoadCredentialEncrypted` line opens the system vault at boot without
`admin unlock`. Make the credential first, because the unit will not start
while the file is missing:

```sh
sudo install -d -m 700 /etc/credstore.encrypted
jatayu --root /srv/jatayu admin export-key \
  | sudo systemd-creds encrypt --name=jatayu-system-key - /etc/credstore.encrypted/jatayu-system-key
```

Run `jatayu users` and `jatayu admin` as the same account, with the same
`--root` and `--runtime /run/jatayu`.

### Connect a desktop or phone

On a fresh install, choose **Connect to an existing one** on the first screen
and paste the link, or scan the QR code on a phone. A desktop that already has
its own vault: open the command palette and choose **Use a vault on another
computer** (it opens Settings → Devices). **Stop using the other computer**
switches back. A desktop sharing its vault adds another computer from
Settings → Devices → Share on your network → *Add a phone or computer*.

**To pair another device**, run `jatayu pair` on the machine holding the vault,
as the same account. It asks whatever is serving the vault (the desktop app
with sharing on, or `jatayu serve`) for a link and a QR code, good once for
five minutes; only one code is live at a time. `--vault` picks the vault
(default: the one the app last opened), `--host box.tailnet.ts.net` puts a
different address in the link, `--desktop` pairs another desk of yours rather
than a phone, and `--link-only` prints just the link. Every pairing also asks
for the vault's password on the new device: a link someone saw over your
shoulder is not enough.

A link names this machine's tailnet address when it has one, then its home
network address. Sharing in the app answers on every network unless you pick
one address, and if the address you picked is gone (a different Wi-Fi, say)
it answers on every network until it is back.

Servers announce themselves on the local network as `_jatayu._tcp.local.`
over mDNS (pairing still needs the link). Clients also probe tailnet peers on
7397: an untagged peer signed in as the same Tailscale user can be paired with
just the code.

The device token goes into the OS keychain (on Linux, a Secret Service). If a
desktop has no keychain, connecting is refused rather than writing the token
to a file. On Android, which has no keychain the library can reach, the token
goes in `tokens.json` in the app's private storage. There is **no offline
mode**: a client keeps no copy, and shows only the connect screen when the
server is unreachable. Client and server need not be on the same release: they
work together unless one is older than the oldest the other still speaks with.
The app then says which of the two to update, and offers the update there and
then if it is the one in front of you.

### Lost devices and forgotten passwords

- **Remove a device** under Settings → Devices, from any device of yours, or on
  the server: `jatayu --vault /srv/jatayu/vault devices list`, then
  `devices remove <name or id>`. On a household server:
  `jatayu --root /srv/jatayu devices list --user sam` (in Docker,
  `docker compose exec jatayu jatayu devices list --user sam`), or the Server
  page. The device is cut off within seconds.
- **Then change the password.** From a connected device or a browser, check
  **Sign out other devices** to remove everything else with it.
- **Forgot the password?** **Forgot your password?** takes the recovery code
  and a new password, on the lock screen or, with no connected device left,
  where a new one connects. With one vault that needs a new link from
  `jatayu pair` first. Without the password or the recovery code, nobody can
  open the vault, the administrator included.

### Browser access over Tailscale

1. In the Tailscale admin console, turn on MagicDNS and HTTPS certificates
   (once per tailnet).
2. On the serving machine, run `sudo tailscale set --operator=$USER` (once per
   machine).
3. On a desktop, turn on Settings → Devices → **Open in a browser**. On a
   headless server, build the interface
   (`npm --prefix ui ci && npm --prefix ui run build`) and run
   `jatayu --vault DIR serve --web --web-ui ui/dist`.
4. Open `https://<machine>.<tailnet>.ts.net:7400/` and sign in with the vault
   password.

Web access binds only this machine's Tailscale addresses, so it is never
reachable through Funnel or `tailscale serve`. By default it admits only
devices signed in as the same Tailscale user; other logins can be allowed in
`web.json`, where `"allowUnlock": false` lets a browser prove who you are
without unlocking a locked vault. Sessions last an hour idle and twelve hours
at most, and all end when the vault locks.

Jatayu talks to the open-source `tailscaled` over its Unix socket
(`TS_SOCKET` overrides the path), so Windows and the macOS App Store build of
Tailscale are not supported. To add a Google or Microsoft account from a
browser, sign in, then copy the address of the page your browser cannot reach
and paste it into Jatayu. Design:
[`docs/plans/web-access.md`](docs/plans/web-access.md).

### A household server

One process serves several people's vaults, each sealed under its owner's
key. Nobody's vault is open at start: each opens when its owner signs in, and
the machine keeps no key that could open any of them. This setup is Unix only.
`--root` and `--runtime` are global flags (or `JATAYU_ROOT`,
`JATAYU_RUNTIME`). Pass the same values to `users` and `admin` as to `serve`.
The commands in the app's household guide carry `--root`; add `--runtime` to
each one if you use it.

```sh
sudo install -d -o "$USER" -m 700 /srv/jatayu
R="--root /srv/jatayu --runtime /run/jatayu"
jatayu $R admin init                  # the system vault; asks for an administrator passphrase
jatayu $R admin backup-key init       # once: backups wait for this; write the code down
jatayu $R serve --multi-user          # runs in the foreground: do the rest in a second shell (or start the unit)
jatayu $R admin unlock                # after each start, unless a systemd credential holds the key
jatayu $R admin backup set --to /mnt/backups   # another disk, or s3://bucket/jatayu
jatayu $R users add sam --name "Sam" --host <address clients use>
jatayu $R users list
jatayu $R pair --user sam             # a link adding another device of Sam's; asks Sam's password
```

`/run/jatayu` exists only under the unit's `RuntimeDirectory`
([Run it as a service](#run-it-as-a-service)). Trying it by hand, use
`--runtime "$XDG_RUNTIME_DIR/jatayu"` instead. Start the server once before
inviting anybody.

- **People.** `admin init --adopt VAULT [--handle H] [--name N]` adopts an
  existing personal vault as the first person and administrator (password from
  a prompt or `JATAYU_ADOPT_PASSWORD`). `users add` prints an enrolment link,
  a QR code and a code, valid 3 days (`--days`, up to 90); the person chooses
  their own password and gets a recovery code. Then there are `users disable`,
  `enable`, `remove --yes`, `usage [--month YYYY-MM]` and `limits` (usage
  caps; `quota_reached` when one is hit).
- **Administration.** `admin token` prints a token for the Settings → Server
  page on a desktop; it reaches only the admin routes. Backups start only
  after `admin backup-key init` and `admin backup set --to DEST`
  (`--every-hours`, `--keep`; `admin backup show` reads it back). Then
  `admin backups status|run|verify`, `admin restore-user` and
  `admin restore-server` cover them.
- **Lost devices and passwords** are
  [above](#lost-devices-and-forgotten-passwords). Behind a proxy, see
  [Behind a reverse proxy](#behind-a-reverse-proxy).
- **Unlocking at boot.** `admin export-key` prints the system vault's key for
  `systemd-creds encrypt` (see [Run it as a service](#run-it-as-a-service)).
  At boot the server reads it from `$CREDENTIALS_DIRECTORY/jatayu-system-key`.
- **Scratch.** Give `--runtime` a memory-backed directory (systemd's
  `RuntimeDirectory=jatayu` gives `/run/jatayu`). The server warns if it is on
  a persistent disk.
- **Restarts.** After a restart every vault stays locked until its owner's
  device returns its key half. `<root>/server/notify.json` can send a
  contentless notice by ntfy or SMTP. The certificate in `<root>/server/tls`
  is never regenerated on its own, because a new one would unpair everybody.
- **Restrictions.** The server's HTTP client reaches public addresses only, and
  stdio MCP connections are refused. Gmail sign-in redirects to the server's
  web-access address, so it needs `--web`. Build with `--features decisions`
  for local sorting models.

Design: [`docs/plans/multi-user.md`](docs/plans/multi-user.md).

### A vault on Postgres

```sh
jatayu --vault ~/hosted init --backend postgres \
  --set url=postgresql://user:password@host:5432/database \
  --set schema=jatayu
jatayu --vault ~/hosted backend                           # show the settings (never secrets)
jatayu --vault ~/hosted backend --set url=postgresql://…  # a rotated password or a moved server
```

- The URL is sealed under the vault key; `JATAYU_DATABASE_URL` overrides it.
  The schema defaults to `jatayu`, not `public`.
- TLS is required for any host other than loopback, unless the URL says
  `sslmode=disable`. The certificate is checked against the platform trust
  store, so a self-signed database certificate must be trusted by the OS.
- With **Supabase**, use the session connection string (port 5432), not the
  transaction pooler (6543).
- The vault still has a local folder holding the header, the lock, the search
  index and the **attachments**, so a second machine opening the same database
  does not get the attachments.
- Jatayu's backups refuse Postgres vaults; the database host backs them up.
  This backend has been tried out but never relied on.

### Updating a server you built

Back up first. Then build the tag of the release your desktop and phones run,
with the same `--features` as before, and restart:

```sh
git fetch --tags && git checkout v<version>
cargo build --release --locked -p jatayu-cli
sudo install -m 755 target/release/jatayu /usr/local/bin/
npm --prefix ui ci && npm --prefix ui run build   # only if you serve --web
sudo systemctl restart jatayu
```

The desktop app and phones can be updated at different times. A release keeps
serving the clients of the last 90 days; one older than that is refused and
told which side to update. That starts with the release after 1.0.0-beta.4:
coming from beta.4 or earlier, update the server and every app together.

## Configuring and operating

These apply to every setup, a single desktop included.

### AI models

Settings → Models has a model for each kind of work. Keys are sealed in the
vault and sent only to the endpoint they were saved for.

| Model | Used for | If unset |
|---|---|---|
| Deep | research, the weekly brief and the nightly review | Everyday does it |
| Everyday | chats, routines, meeting and mail summaries | the assistant is off |
| Fast | quick help as you type, mail sorting, reply chips, drafting replies ahead | not done (reply chips use Everyday) |
| Voice mode | answering when you talk | Everyday answers |
| Sorting | sorting mail into your own categories | Fast sorts into the standard categories |
| Speech | meeting notes, voice, calls | nothing turns speech into text, so meeting notes cannot be switched on |
| Voice | spoken answers | the assistant cannot be talked to |
| Image | making pictures | nothing can make a picture |

- **One protocol.** Every chat model is reached over the OpenAI
  chat-completions API. The presets are OpenAI, Google and OpenRouter (every
  model); Anthropic (chat and Sorting only); Local (everything on this
  computer, with chat through Ollama at `http://localhost:11434/v1`; LM Studio
  is at `http://localhost:1234/v1`); and Custom (any OpenAI-compatible
  server, model by model).
- **Plain `http://` is for this computer and your home network only:**
  loopback, a private IP address, a name with no dot, or one ending `.local`,
  `.lan`, `.home.arpa` or `.internal`. None of these needs a key, and beyond
  loopback what is sent is not encrypted. Anywhere else needs `https://`.
  Reasoning effort is unset by default, so nothing is sent.
- **Local models** are downloaded in Settings → Models, each pinned by URL,
  size and SHA-256, from github.com and huggingface.co. They include speech
  recognisers (Parakeet V3, Whisper Turbo, Qwen3-ASR, Cohere Transcribe,
  TinyASR), sorting models (d3 lite, nano, mini), voices (Phonon, Kokoro,
  Chatterbox Turbo, Zonos3-mini, Caramel-2, Maya2) and image models (FLUX.2
  klein, Z-Image Turbo, through sd-cli). They live in the data folder's `models/`
  (inside the default vault's folder, or beside a vault kept elsewhere).
  Backups never include them.
- **Hardware.** The Local preset uses d3 lite under 8 GiB of RAM and d3 nano
  otherwise, and offers pictures only when a graphics card has 6 GiB free.
  llama.cpp runs on Metal on Apple silicon and on Vulkan on Linux and Windows
  (on the card when the model fits, otherwise on the CPU). It runs on the CPU
  on an Intel Mac. Models unload after 15 minutes idle.

### The model server

The speech, voice, decision and picture models Jatayu runs can answer your other
programs too, over OpenAI's API, without being loaded twice. There is no chat model in
it: ask Ollama for that.

**From Jatayu on your computer.** Settings → Models → **Where models run** → **Let
other programs use them**. It shows the address (`http://127.0.0.1:7396/v1`) and a
key to copy. Only programs on that computer can reach it, and it goes on while your
vault is locked.

**On its own, with Docker**, for a computer without Jatayu, or one with the graphics
card:

```sh
cd crates/jatayu-model-server/deploy               # for compose.yaml
docker compose up -d                               # downloads a small recogniser and voice
docker compose exec models jatayu-model-server key
```

`JATAYU_MODELS=medium docker compose up -d` (or `large`) takes the pairings Settings
offers; names separated by commas take any others
(`docker compose exec models jatayu-model-server models` lists them). `compose.yaml` has the lines for
a graphics card and for answering your whole network, which it does not until you
say so. linux/amd64 only. On a Mac, where a container cannot use the graphics card, run
`/Applications/Jatayu.app/Contents/MacOS/jatayu-app model-server`, which opens no
window.

```sh
curl http://127.0.0.1:7396/v1/audio/transcriptions -H "Authorization: Bearer $KEY" \
  -F file=@talk.m4a -F model=whisper-1
```

- **Routes:** `/v1/models`, `/v1/audio/transcriptions` (`json`, `text`,
  `verbose_json`, `srt`, `vtt`, and `stream`), `/v1/audio/speech` (`wav`, `opus`,
  `pcm`; anything else gets a WAV), `/v1/decisions` and `/v1/images/generations`.
- **A model it does not have is not an error.** `whisper-1` and `tts-1` get the
  default of their kind: the model Jatayu uses, or with Docker the first one named.
  The `x-jatayu-model` header says which answered.
- **Jatayu can use it as well.** Under **Where models run**, choose **On a model
  server** and give its address and key. `jatayu serve` and a household server take
  `JATAYU_MODEL_SERVER` and `JATAYU_MODEL_SERVER_KEY`. Jatayu then loads none of these
  models itself.

Design: [`docs/plans/model-server.md`](docs/plans/model-server.md).

### From your phone and by email

The iPhone and Android apps (coming soon) are the way the assistant reaches
you away from the computer. They ring for a call from a routine or a job, show
notifications, and open the assistant in the conversation that answers.
Notifications and calls go through a [push relay](docs/relay.md). A build
without one can use a key of your own from Apple, entered in Settings →
Notifications; [docs/mobile.md](docs/mobile.md) says how to
make one. What goes through the relay is encrypted to your phone. You choose
there whether notifications show the message or only that there is one. Event
reminders, deadlines, medication doses, and task reminders that go to your
phone, are scheduled on the phone itself for three days ahead, so they come with
your computer off.

When no phone app can be reached, a notification goes to Jatayu's own chat,
and by email from the mail account chosen in Settings → Notifications → Sources when
one is set. A call rings the phone app; if nobody answers, the result goes as
a notification when possible, and by email when one is set. A call needs a
speech model and a voice.

### MCP: agents in, and connections out

**Letting other AI tools use the vault.** The MCP server is off by default.
Turn it on in Settings → Connections → Other AI tools. It serves
Streamable HTTP at `http://127.0.0.1:7398/mcp` and refuses a browser `Origin`
that is not local. The panel shows an access key, the token, once:

```sh
claude mcp add --transport http jatayu http://127.0.0.1:7398/mcp \
  --header "Authorization: Bearer <the token>"
```

A client that can only launch a command uses
`{ "command": "jatayu", "args": ["mcp"] }`. `jatayu mcp` is a pipe to the
running listener: it reads the port and token from `mcp.json` and opens no
vault of its own. On a headless machine, `jatayu serve --mcp` starts the
endpoint. If no token exists it makes one and writes it to `mcp-token` in the
settings folder (mode 0600); the token is never printed. `--mcp-listen` on an
address other than loopback warns that traffic is plaintext.

A token is a device: remove it as you would a phone. The panel can narrow a
token to particular apps, and Money, Screen time, Files and Health tools are
offered only to a token that names those scopes. Delete tools are absent
unless you allow them, and a locked vault lists no tools.

**Letting the assistant use other services.** Settings → Connections makes
the assistant an MCP client. There are presets for Slack, Google Drive,
Linear, GitHub, Paseo, Chrome and Datadog, and any other server can be added by
URL or command. Each tool is set to Allow, Ask or Off. Routines and jobs use
only connections switched on for unattended use. Credentials are sealed in the
vault. A connection that runs a program (stdio) can be created only at the
computer itself, and never on a household server. Design:
[`docs/plans/connections.md`](docs/plans/connections.md).

### Backups and restore

Settings → Backup makes sealed, date-stamped, deduplicated copies every 1, 6,
24 or 168 hours and keeps between 1 and 100 of them. A copy can go to:

- **a folder**;
- **`s3://bucket/prefix`**, signed in with `AWS_*` variables, an `~/.aws`
  profile or a pasted key. S3-compatible services (R2, B2, MinIO, Wasabi) work
  with `--endpoint`;
- **`gs://bucket/prefix`**, signed in with a key file,
  `GOOGLE_APPLICATION_CREDENTIALS` or gcloud's application default
  credentials.

A copy opens with the vault's password. It holds the database, attachments,
mail packs, recordings not yet written up and the Files folder. Unless you
leave it out, it also holds the settings folder, including
the paired devices, the server key and the MCP token. It never holds the
models, the mail search index or the keychain key.

```sh
jatayu backups status
jatayu backups run [--to DEST] [--keep N] [--no-config]
jatayu backups list [FROM]
jatayu backups verify [FROM] [--read]       # --read downloads and opens the newest copy
jatayu restore FROM INTO [--snapshot NAME] [--config] [--files-to DIR] [--unencrypted]
```

**To restore**, choose **I already use Jatayu → In a backup** on a new
computer (**Restore from a backup** on a phone), or Settings → Backup → Copies
→ **Restore…** on one that has a vault. The app puts the copy in a new folder,
opens it, and keeps the vault it replaced.

The CLI's `restore` is for servers and scripts. `INTO` must be empty or not
exist yet. `--config` puts the settings back without overwriting existing
files, and `--files-to` puts the Files folder somewhere else. A backup whose
header says "not encrypted" is refused without `--unencrypted`, because anyone
who can write to the destination could have replaced that header. To open the
result in the desktop app, quit it and point `last-vault` in the settings
folder at the restored folder.

Two other commands look similar but do different jobs. `jatayu backup DIR`
makes a one-off plain copy of the vault folder, still sealed. `jatayu export`
writes **decrypted** Markdown, iCalendar and CSV, and is not a backup.

### Network and privacy

- **No telemetry, crash reporter or analytics.** Once a day the desktop app
  asks GitHub for the newest release, which tells GitHub your address and the
  User-Agent below and nothing else; Settings → General → Updates turns it
  off. The webview's
  content security policy allows no outbound connections. Requests that name
  the app carry the User-Agent `Jatayu/<version> (+<repository URL>)`; pages
  fetched to be read say `Mozilla/5.0 (compatible; Jatayu/<version>;
  +<repository URL>)`.
- **Outbound connections happen only for features you use.** The main ones:
  the model, speech, voice and image providers you configured; your mail
  accounts' IMAP/SMTP and OAuth endpoints; Google, Microsoft Graph and CalDAV
  calendars; calendar subscriptions and feeds; remote images for senders you
  allowed; model downloads from github.com and huggingface.co; your backup
  buckets; library look-ups (iTunes, TVMaze, MusicBrainz, Steam, Wikipedia,
  DuckDuckGo, Open Library); weather and air quality (Open-Meteo); maps
  (OpenStreetMap services), Hacker News search, podcast directories, food
  databases and Plaid; the assistant's web search (DuckDuckGo, or Brave
  Search or Exa with a key of your own) and the pages it reads, when switched
  on; the push service of each phone or browser you turned notifications on
  for (Apple's, Google's or
  Mozilla's: a browser's are encrypted to it, and so are the iPhone app's
  through a [push relay](docs/relay.md); with an Apple key of your own, Apple
  can read their title and text); and the MCP servers you connected.
- **At rest.** Your password goes through Argon2id (64 MiB, 3 passes, 4
  lanes) to unwrap a random 256-bit key. Each record is sealed with
  XChaCha20-Poly1305, and attachments in 256 KiB chunks.
- **Not encrypted:**
  - the `vault.json` header (name, backend, KDF parameters, salt, wrapped key,
    lock timers);
  - the clear index columns that queries need: dates, statuses, ids, tracker
    values, the category each conversation is sorted into, mail flags and
    sizes, money transaction days;
  - the Files folder, which is plain files by design. Health files, and every
    file on a household server, are sealed;
  - exports, and decrypted copies of open files in the cache, which are
    deleted when the vault locks;
  - the settings folder, including the MCP token and the server's private key.
- **What a model provider sees:** the system prompt (your profile, memories,
  skills), the recent part of the conversation (at most 80 messages and
  60,000 characters), what is on screen, and tool results. Mail access is
  switched per account; the assistant always asks before sending, another AI
  tool you connect asks too unless you choose Send without asking for an
  account, and routines can draft but never send. A fully local setup is
  possible, with a loopback LLM and downloaded speech, voice and sorting models.

### Ports and environment variables

| Port | What | Bound to |
|---|---|---|
| 7396 | The model server, and the desktop app when other programs may use its models (plain HTTP) | `127.0.0.1` by default |
| 7397 | Vault server for paired devices (TLS) | `0.0.0.0` by default |
| 7398 | MCP (plain HTTP) | `127.0.0.1` by default |
| 7399 | Screen-time collectors and the browser extension (desktop app) | `127.0.0.1` |
| 7400 | Web access (HTTPS) | this machine's Tailscale addresses |
| 5353/udp | mDNS announcement as `_jatayu._tcp.local.` | the local network |
| 11434, 1234 | Ollama, LM Studio (not Jatayu's own) | loopback |

| Variable | Meaning |
|---|---|
| `JATAYU_VAULT` | Vault folder for the CLI (`--vault`, `-C`) |
| `JATAYU_PASSWORD` | Vault password for the CLI and `serve` |
| `JATAYU_ROOT`, `JATAYU_RUNTIME` | Household server state and scratch directories |
| `JATAYU_ADOPT_PASSWORD` | Password of the vault adopted by `admin init --adopt` |
| `JATAYU_BACKUP_CODE` | Backup code for `admin restore-user` and `admin restore-server` |
| `JATAYU_WEB_UI` | Built interface for `serve --web` |
| `JATAYU_DATABASE_URL` | Overrides a Postgres vault's stored URL |
| `JATAYU_MODEL_SERVER`, `JATAYU_MODEL_SERVER_KEY` | Where `serve` runs its local models, when not itself: the address and key of a model server |
| `JATAYU_MODELS`, `JATAYU_MODELS_LISTEN` | The model server's own: what to download and use, and the address to listen on |
| `TS_SOCKET` | Path to `tailscaled`'s socket |
| `CREDENTIALS_DIRECTORY` | Set by systemd; holds `jatayu-system-key` |
| `JATAYU_FORCE_REMOTE=1` | Makes the desktop app reach a server on the same machine over the network, as a client would (for testing) |

## Building

### First change in five minutes

- **Interface only.** Needs only Node 22.12 or newer: no Rust, WebKitGTK or
  CMake. Run `make ui` and open `http://localhost:5273/?unlocked`.
- **Rust.** `make setup`, then `make test ARGS="-p jatayu-core"`.
- **Before a pull request.** `make lint && make test` (see
  [Contributing](#contributing)).

### Prerequisites

| | What you need |
|---|---|
| Every OS | rustup (`rust-toolchain.toml` pins Rust 1.99; the minimum is 1.96). Node 22.12 or newer (CI uses 24, from `ui/.nvmrc`). A C/C++ compiler and CMake. Docker, for the `make test-*` suites |
| Linux | `make setup` runs `scripts/setup-linux.sh` (apt, dnf or pacman). It installs WebKitGTK 4.1, GTK 3, ayatana-appindicator, PipeWire/SPA and ALSA headers, and libclang. **It does not install CMake.** The desktop app needs a newer PipeWire than Ubuntu 22.04's 0.3.48, so build it on Ubuntu 24.04 or newer, as releases are. On older systems you can still build the `jatayu` CLI. |
| macOS | Xcode's command line tools, made ready with `sudo xcodebuild -license accept && sudo xcodebuild -runFirstLaunch`. `make setup` checks this and installs CMake with Homebrew |
| Windows | No setup script. Before building, set what the release workflow sets, or linking fails with LNK2038: `RUSTFLAGS=-C target-feature=+crt-static`, `LLAMA_STATIC_CRT=1`, `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded`, `STATIC_VCRUNTIME=true` |

The first Rust build downloads sherpa-onnx's prebuilt library (about 20 MB),
because `jatayu-server`, a default workspace member, turns local speech on by
default. To build offline, fetch the archive once with
`scripts/sherpa-archives.sh DIR <archive name>` and set
`SHERPA_ONNX_ARCHIVE_DIR=DIR`.

`make setup` installs the Tauri CLI that `make build` and `make dist` use: the
npm package `@tauri-apps/cli`, pinned at 2.12.6 in `ui/package.json`.
(The TestFlight job has a newer one of its own, in `scripts/ios-cli`.)
`make run` (`scripts/dev.sh`) and the phone builds still call the
**cargo-installed** CLI, so install that too:

```sh
cargo install tauri-cli --version '^2' --locked
```

### Run

```sh
make setup      # system packages, npm packages, the npm Tauri CLI
make run        # the desktop app with hot reload, under a memory cap (JATAYU_DEV_MEM, default 8G)
make ui         # the interface alone in a browser, on a mock backend (needs only Node)
make cli ARGS="list"
```

`make ui` serves `http://localhost:5273` with sample data, and the demo
password is `jatayu`. The mock backend exists only in development builds
outside the Tauri shell. URL switches change how it starts: `?unlocked` skips
the lock screen, `?fresh` starts with no vault (for onboarding),
`?section=<app>` opens an app, `?theme=<name>` forces a theme, and `?mobile`,
`?multiuser` and `?readonly` show those modes. `make run` uses the same port
with `strictPort`, so the two cannot run at once.

`make` on its own lists every target. The Makefile is a thin wrapper over
`scripts/*.sh`, cargo, the Tauri CLI and `npm --prefix ui`, and `ARGS` passes
arguments through.

### Build

```sh
make build      # target/release/jatayu-app, optimised, no installers
make dist       # every installer this platform makes, into target/dist/bundle/ (slow)
```

`make dist` runs the same command as the release workflow (`--profile dist`).
On Linux, unlike CI, it lets Tauri download the AppImage tools without
checksums. Both targets run 8 compiler jobs (one build peaked at 5.6 GB); use
`JOBS=4` on a smaller machine.

On Wayland, an uninstalled binary shows a generic icon, because GNOME finds
icons through a `.desktop` file. `make desktop-entry` registers the binary you
built, and also writes the hidden `app.jatayu.Jatayu.desktop` that the desktop
portals need for global shortcuts and writing help. Re-run it after
`make clean`, and use `make undesktop-entry` to remove it. You may need to log
out once.

### Test

```sh
make test                          # the workspace, then -p jatayu-app, under a memory cap
make test ARGS="-p jatayu-core"    # one crate
npm --prefix ui run check          # Prettier, ESLint, svelte-check, UI tests, types-drift
node ui/scripts/<name>.test.mjs    # one UI test file
make test-speech                   # jatayu-service with speech,decisions: also builds llama.cpp
```

`make`, `scripts/test.sh` and `scripts/dev.sh` build under the `checked`
profile, into `target/checked`: release's optimisation with debug assertions
on. There is no debug build unless you ask for one, with `PROFILE=dev` for
`make` or `JATAYU_PROFILE=dev` for the scripts; its tree once grew past 90 GB.
Pass `--profile checked` when you call cargo yourself.

`scripts/test.sh` runs `cargo test` in a systemd user scope capped at
`JATAYU_TEST_MEM` (default 6G) with swap off. `JATAYU_TEST_JOBS` (default 4)
sets build jobs and `JATAYU_TEST_CPU` (default 400%) the CPU quota; macOS gets
the job cap only. `jatayu-app` is not a default workspace member, because it
links the webview, so a plain `cargo test` skips it and `make test` runs it
separately. **`make test` skips `jatayu-app` without saying so** when the
WebKitGTK headers are missing, and whenever `ARGS` is set. CI always
runs it.

Integration suites start throwaway Docker containers and remove them
afterwards:

| Target | Runs against |
|---|---|
| `make test-postgres` | `postgres:16-alpine` on port 55432: the storage conformance suite and schema golden |
| `make test-imap` | Dovecot |
| `make test-smtp` | Mailpit |
| `make test-mail` | Dovecot and Mailpit: the mail sync engine end to end |
| `make test-caldav` | Radicale |

- **Your own Postgres:** set `JATAYU_TEST_DATABASE_URL=postgresql://…/scratch`
  and run `cargo test -p jatayu-store-postgres`. **The named database is
  emptied.**
- **Real models:** tests that need them are `#[ignore]`d *and* gated on
  variables such as `JATAYU_TEST_SPEECH=1`. The first run downloads close to
  1 GB.
- **How good the drafts, briefs and sorting are:** twelve made-up people with a
  mailbox, a life and an answer key each, played through the real application
  and marked. [`scripts/evals/README.md`](scripts/evals/README.md) says how to
  run them, with or without a key.
- **Phones:** `scripts/phone-test-vault.sh` serves a throwaway demo vault with
  a pairing link.

### Generated files and snapshots

These checked-in files are generated, and tests compare against them. When you
change what they describe, regenerate them and commit the result:

| File | Regenerate with | Checked by |
|---|---|---|
| `crates/jatayu-service/surface.json` (the command surface) and `ui/src/lib/generated/` (`commands.ts`, `api.ts` and `positional.json`) | `make fix`, or `UPDATE_SURFACE=1 cargo test -p jatayu-service --test surface` then `npm --prefix ui run gen:api` | `make test`; `make lint` and CI fail if the client is stale |
| `crates/jatayu-service/mcp.json`, `wire_names.json`, `change_events.json` | `UPDATE_SURFACE=1 cargo test -p jatayu-service` (every snapshot of that crate) | `make test` |
| `crates/jatayu-service/tests/offered_tools.txt` (the tools each kind of turn is offered, in order) | `UPDATE_SURFACE=1 cargo test -p jatayu-service --lib offered` | `make test` |
| `crates/jatayu-core/schema/record-schema.json` | `UPDATE_SCHEMA=1 cargo test -p jatayu-core --features schema --test schema` | CI, with the same command and `node ui/scripts/check-types-drift.mjs` |
| `crates/jatayu-core/schema/shapes.json` (the shape of what is sealed, per schema version) | `UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes`, after the row above | `make test` |
| `tests/fixtures/schema-golden.json` in the SQLite and Postgres stores | `UPDATE_SCHEMA_GOLDEN=1` (Postgres needs `JATAYU_TEST_DATABASE_URL`) | `make test` |
| `crates/jatayu-vault/tests/fixtures/frozen*/` | each generation is written once: see `tests/fixture_writer.rs` | `make test` |
| `crates/jatayu-core/tests/pinned_strings.rs` | **never**: changing a seal label orphans existing data | `make test` |

Every service command also needs a mock answer in `ui/src/lib/mock/mock*.ts`, or
`ui/scripts/mock-coverage.test.mjs` fails. In
`crates/jatayu-service/src/service.rs`, raise `PROTOCOL` when you add something
a client may rely on. Removing or narrowing a command or argument, or changing
a result's shape, also raises `MIN_PROTOCOL`, and only after the old way has
been answered for 90 days.

### Lint and format

```sh
make lint       # cargo fmt --check, clippy -D warnings (workspace and jatayu-app),
                # npm run check, and a check that the generated client is current
make fix        # everything lint can fix itself, and regenerates surface.json and the client
```

`make lint` runs no Rust tests. Rust is formatted with
`use_small_heuristics = "Max"`. The interface uses Prettier (no semicolons,
single quotes, width 100) and ESLint for correctness only.

### CI

| Workflow | When | What |
|---|---|---|
| `check.yml` | every push to `main`, every PR | **Rust:** fmt, clippy, `cargo test` and `cargo test -p jatayu-app` with a Postgres service. **Rust (local models):** fmt, clippy and test of `jatayu-service`, `jatayu-models` and `jatayu-model-server` with `speech,decisions`. **Interface:** `npm run check`, a release build, a check that the generated client is current, the browser-extension tests and a package check |
| `platforms.yml` | every push to `main`, every PR, and by hand on a branch | Compiles and lints the app for macOS, Windows, iOS and Android |
| `retry-runners.yml` | when `platforms.yml` or `release.yml` fails, and by hand | Runs the jobs again that GitHub had no computer for, which with Macs is often. A run with a job that failed on its own is left as it is |
| `audit.yml` | weekly, and when lockfiles change | `cargo audit` and `npm audit --omit=dev` |
| `release.yml` | by hand only | Builds installers and extensions, and optionally a draft or published release |
| `pages.yml` | pushes to `main` touching `site/`, and the `launch-film` release | Publishes `site/` to GitHub Pages |

The tests run on Linux only. Code for another system is compiled by
`platforms.yml`, and run by whoever has one.

### Releasing (maintainers)

Run **Release** from the Actions tab. Its inputs are `platforms` (`all`,
`linux`, `macos`, `windows`), `release` (`none`, which keeps artifacts for 14
days; `draft`; `publish`) and `tag` (default `v<version>`).

The plan job fails unless these agree with the version in
`crates/jatayu-app/tauri.conf.json`:

- `[workspace.package]` in `Cargo.toml` (which also moves `Cargo.lock`) and
  `ui/package.json`;
- in `tauri.conf.json`, `bundle.windows.wix.version` (must start with
  `<version>.` and be higher than the last release's) and Android
  `versionCode` (must fall in that version's block of 1,000);
- in `extensions/browser/manifest.json`, `version_name`, and `version`, which is
  the `wix.version` above (browsers take whole numbers only);
- `version-name` in the GNOME extension's `metadata.json`.

The Mac and iPhone build numbers take care of themselves. The Mac app is
numbered after the run (never below `bundle.macOS.bundleVersion`). A
`publish` run also uploads the iPhone app to TestFlight, numbered one more
than the highest build App Store Connect already has
(`scripts/ios-next-build.mjs`); a `draft` run does not, so nothing reaches
anybody until it is published.

`draft`, `publish` and a TestFlight upload are made from `main` only; on any
other branch the run stops at once. A build with `release` set to `none` and
TestFlight not ticked works from any branch and reads no secret, so its Mac app
is signed ad hoc and not notarised. The jobs that sign or publish run in the
`release` environment, which a repository setting limits to `main`, and the
secrets are kept there (`gh secret set NAME --env release`). Do not set them on
the repository: any branch can read those, and the environment's copy wins.

`draft` and `publish` also need these secrets, and fail at once without them:

| Secret | What it is |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The key updates are signed with. `scripts/updater-key.sh` makes it once and writes the public half to `crates/jatayu-app/updater.pub`, to be committed. |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` | A **Developer ID Application** certificate with its private key, exported as a `.p12` and base64-encoded, and the password of that export |
| `APP_STORE_CONNECT_KEY_ID`, `APP_STORE_CONNECT_ISSUER_ID`, `APP_STORE_CONNECT_KEY` | An App Store Connect team key with the **Admin** role, for notarising and for TestFlight (an App Manager key is refused for the iPhone app's cloud signing) |

Installed copies trust a second, spare key as well
(`crates/jatayu-app/updater-spare.pub`). `scripts/updater-key.sh spare <file>`
makes it; keep its private half offline and never in CI. A key is retired by
shipping a build whose list leaves it out. Losing both keys means no installed
copy can be updated again.

When the first key is lost or has to be dropped: empty `updater.pub`, make a new
key with `scripts/updater-key.sh`, commit it, and run **Release** as a `draft`.
Then, where the spare is kept, describe, sign and seal that draft's installers
with the spare (the commands at the top of `scripts/update-manifest.mjs`, with
`--private-key-path` for the signer), upload that `latest.json` over the
draft's, and publish. Copies already installed believe it because of the spare,
and what they update to trusts the new key.

Every release, alphas included, is published as the latest one, and installed
copies offer it within a day. To try one first, choose `draft`: nobody is
offered a draft. Publish it with "Set as the latest release" ticked. A release
cannot be taken back from those who installed it, only followed by a newer
one. An asset already on a release is never replaced. How updating works is in
[`docs/plans/updates.md`](docs/plans/updates.md).

## Contributing

There is no CONTRIBUTING file or PR template yet. Open an issue or a pull
request. For a security hole, do neither: [`SECURITY.md`](SECURITY.md) says
how to report one privately.

**Adding something?** [`docs/plans/adding-things.md`](docs/plans/adding-things.md)
has the steps for each kind of thing -- a command, an assistant tool, a model
provider, a third-party service, a platform, a card, an app -- where each goes,
what it is named, and which test tells you it is not finished.

- **Commits.** History is linear: each change lands as one squashed commit.
  The title is a single plain-English sentence in the imperative ("Keep a
  draft being written out of the thread beside it…"), with ` -- ` between the
  gist and the detail, and any body in prose. Don't use `feat:`-style prefixes.
- **Tests come with the change.** Run `make lint` and `make test` before you
  push, and the matching `make test-*` suite when you touch mail, CalDAV or
  Postgres. Regenerate snapshots on purpose (see
  [Generated files and snapshots](#generated-files-and-snapshots)), and add a
  mock answer for every new command.
- **Refactors preserve behaviour.** A refactor may not change any byte written
  to a vault, any wire string (a name sent between client and server, as in
  `wire_names.json`) or export string, any command or tool name, scope or
  effect, or any change event. A snapshot update in a refactor needs a reason
  line by line (see `docs/plans/architecture-refactor.md`).
- **Seal labels never change.** A seal label is the string a record is sealed
  under, such as `jatayu.task.v1:<id>`. Each is pinned in
  `crates/jatayu-core/tests/pinned_strings.rs`, because changing one orphans
  the data already sealed under it.
- **Platform code** goes in a module per platform (`mod.rs` with `linux.rs`,
  `macos.rs` and `windows.rs`), chosen in one place.
- **No personal data** in tests, fixtures, prompts, docs or screenshots. Use
  the fictional persona, Sam Weatherby, an illustrator in Lisbon. The twelve people
  the evals run on (`scripts/evals/README.md`) are made up too.
- **Design notes** go in `docs/plans/`: write one for a new feature, and add
  its line to [the index](docs/plans/README.md). Most
  existing notes say "Delivered" and are kept as written, as the reasoning
  behind what was built. Where an older note points at a section of "the
  README", that section is now in [`docs/design.md`](docs/design.md).
- **Third-party notices.** `THIRD-PARTY-NOTICES.md` is maintained by hand. Add
  an entry when you ship a new dependency, model or font.

## Project layout

The workspace has 29 crates, most of them layered from bottom to top:
`os` → `core` → `store-sql` → `store-sqlite` / `store-postgres` → `vault` →
`service-base` → `service-infer` → `models` → `service` → `server` → `cli` / `app`.
`assistant` stands on `core` alone, beside the storage crates, and the
service uses it.

| Crate | Role |
|---|---|
| `jatayu-os` | What the operating system answers, one function each with a file per system behind it: file modes, child processes, memory. Depends on nothing here |
| `jatayu-core` | Domain model, crypto envelope, storage traits, search. No UI, platform or async runtime |
| `jatayu-assistant` | The assistant: its tools, prompts, briefs, the nightly dream and what is on screen. On top of the core, which cannot name it |
| `jatayu-store-sql` | The one SQL backend: schema, queries, cascades and the clear/sealed split, shared by both dialects |
| `jatayu-store-sqlite` | The default SQLite driver |
| `jatayu-store-postgres` | The Postgres driver, Supabase included |
| `jatayu-vault` | Wires core to the backends; platform paths; the keychain |
| `jatayu-transfer` | Export and import: Markdown, iCalendar, CSV and OPML, as a zip or a folder |
| `jatayu-mail` | MIME, sanitising, threading, compose, IMAP and SMTP adapters |
| `jatayu-mailindex` | Mail search (tantivy) behind a sealed directory |
| `jatayu-docindex` | Search over the Files folder's documents |
| `jatayu-connect` | MCP client (Streamable HTTP and stdio, OAuth) |
| `jatayu-mcp` | MCP JSON-RPC translation, with no I/O |
| `jatayu-service-base` | What the command surface stands on: the error type, the caller and its scopes, events, the task supervisor, retry schedules and the one HTTP client. Re-exported by `jatayu-service` |
| `jatayu-service-infer` | The local engines in processes of their own: the protocol a worker speaks and the pool that runs them. Re-exported by `jatayu-service` |
| `jatayu-service-engines` | How a model is talked to: the connection a vault's settings become, the one-shot ask and the streamed answer. Re-exported by `jatayu-service` |
| `jatayu-models` | The models that run on this computer: recognisers, voices, decision and picture models, their downloads, and where each runs. Re-exported by `jatayu-service`. Features `speech`, `decisions` |
| `jatayu-model-server` | Those models for other programs, over OpenAI's API: a listener the app mounts, and a program of its own ([The model server](#the-model-server)) |
| `jatayu-service-docs` | A reader and a writer for each document format, the sealed cache of what was parsed, and the process a file is read in. Re-exported by `jatayu-service` |
| `jatayu-service` | The command surface (`Service::call`, by name, JSON in and out), the assistant, scheduler, feeds and mail sync. Features `speech`, `decisions` |
| `jatayu-server` | Serving a vault: TLS, local socket, pairing, MCP, web access, multi-user |
| `jatayu-cli` | The `jatayu` binary |
| `jatayu-focus` | Focused app, idle time and screen lock on Windows, macOS, X11, wlroots and KDE |
| `jatayu-apple-speech` | The speech recogniser and voices macOS and iOS come with, through a small Swift package |
| `jatayu-app` | The Tauri shell: window, tray, media, audio, panel, hotkeys. Not a default member |
| `jatayu-phone` | A Tauri plugin (Kotlin and Swift) for phone usage, the focus guard, health data and contacts. Android and iOS only |
| `jatayu-sources` | The contract a source of health data is written to |
| `jatayu-source-libre` | FreeStyle Libre, as one of those sources |
| `jatayu-relay` | The push relay, a small server of its own (`docs/relay.md`) |

| Folder | What is in it |
|---|---|
| `ui/` | The Svelte 5 + TipTap interface. Vite builds four pages (the app, writing help, the corner panel, voice typing). `src/lib/api.ts` is the single boundary to Rust (its parts are in `src/lib/api/`, with the plain calls generated), `src/lib/types.ts` mirrors the Rust types by hand (in `src/lib/types/`), `src/lib/apps.ts` is the table of apps, `src/lib/mock/mock*.ts` is the mock backend, and tests are in `scripts/*.test.mjs` |
| `extensions/` | The browser extension (plain MV3 JavaScript, no build step; `make extension` packages it) and the GNOME Shell screen-time extension |
| `scripts/` | Setup, dev and test runners; pinned downloads (`sherpa-archives.sh`, `appimage-tools.sh`); `desktop-entry.sh`, `android-env.sh`, `phone-test-vault.sh`; the wake-word training pipeline in `wakeword/` |
| `data/` | Made-up data the app is tried and tuned on: [`personas/`](data/README.md), twelve people with a life, their mail and the answers |
| `docs/` | [`design.md`](docs/design.md) (the design rationale), [`mobile.md`](docs/mobile.md) (Android and iOS builds) and [`plans/`](docs/plans/README.md), one design note per feature, listed by area |
| `vendor/` | Patched crates, each with a CHANGELOG saying why and when it goes: `eventsource-stream` (streams that start with a byte order mark), `llama-cpp-sys-2` (a newer llama.cpp, two more voices, no Vulkan SDK), `mail-parser` (a limit on mail inside mail), `sherpa-onnx` (recogniser confidence), `tao` (iOS launch and push answers), `tinyasr` (not yet published under its present licence) and `wry` (new windows on phones and a Mac, Android photo fields and full screen) |
| `site/` | The project website, published by `pages.yml` |
| `launch/` | The launch film: a storyboard and a Remotion project made from real screens of the mock interface |

### Phones

The Android (8.0 or newer) and iOS (16 or newer) apps keep a vault of their own
or connect to a computer that holds one. They are built from
`crates/jatayu-app` and `ui/` and are not released yet. Android has been checked
only on the emulator and iOS only in the simulator. For example, for an
Android phone:

```sh
. scripts/android-env.sh
cd crates/jatayu-app
cargo tauri android build --debug --target aarch64 --apk
```

[`docs/mobile.md`](docs/mobile.md) covers SDK setup, iOS, signing and the
phone layout checks.

## Licence

[MIT](LICENSE). The bundled typefaces (Inter and Source Sans 3, both SIL Open
Font License 1.1), the native libraries and the models keep their own
licences. Their texts are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
