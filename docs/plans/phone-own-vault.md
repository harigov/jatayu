# The phone keeps its own vault

Until now the phone app has always been a remote client (`docs/mobile.md`):
the vault, its search index, the models and every background task lived on
a computer the phone paired with. Somebody with only a phone could not use
Jatayu at all. This plan lets the phone keep the vault itself. The service
runs inside the app, and the models come from one cloud account, OpenRouter,
connected in one tap.

Connecting to a computer stays exactly as it is. The setup screen now offers
both: **"Keep everything on this phone"** and **"Connect to a computer"**.

Decided with Hari (Dec 20 2026):

- Both phones, iPhone and Android, in one go.
- **OpenRouter never sends anything to a provider that keeps or trains on
  what it is sent.** This is not a setting the person can turn off. The data
  is too personal, and people would not know what they were agreeing to.
- Meeting notes are not offered on iOS.
- Later, not here: syncing a vault between devices, and the project's own
  Google and Microsoft sign-in. Until then a phone-only person adds mail with
  an app password (Gmail, iCloud, Yahoo).

## Platform differences live behind named interfaces

The convention is in `docs/plans/architecture-review.md`, "Platforms: the
convention". When a difference depends only on the operating system, there
is a module per system, picked once. This plan adds a second case. **When
what differs is the program hosting the service** -- the desktop app, the
phone app, the Docker server, the command line -- **it is an interface that
the host hands the service once, at start.** The Linux desktop and the
Linux server are the same operating system and still differ; a Mac could
print with Chrome or with WebKit.

These live in `jatayu_service::host`. Each one is process-wide, like
`infer::enable_parse`: they are facts about the program, not about a vault.
Each one has a default, which is what the desktop, the server and the CLI
already did, so none of them change. The phone shell replaces the defaults
in its `setup`.

| Interface | What it does | Implementations |
|---|---|---|
| `host::pages::PageRenderer` | Draws an HTML page as a picture, and prints one as a PDF. Nothing on the page may reach the network or run a script. | `ChromiumRenderer` (desktop, server, CLI: today's headless Chrome); `PhoneRenderer` in `jatayu-app`, whose native halves are WebKit on iOS and Android's WebView; `NoRenderer` |
| `host::folders::FolderAccess` | Put, get, list and delete named files in a folder the person picked through the system (Android's document tree). It is the backup target "a folder on this phone". | `PhoneFolders` in `jatayu-app` (Android); none elsewhere |
| `host::Capabilities` | What this host can do at all: start other programs, drive a browser, run local models, record meetings, serve other devices. The service refuses plainly, and the interface hides. | `Capabilities::FULL` (default), `Capabilities::PHONE` |

Two things already worked this way and only needed documenting:

- **Reading documents.** A host that calls `infer::enable_parse()` reads
  documents in a separate worker process. One that doesn't reads them in
  this process. The phone never calls it, because iOS cannot start
  processes.
- **Speech.** This is the per-device choice in `device_speech`. The phone
  uses its built-in recogniser and voices, or a cloud model.

The rule for every interface: **shared logic stays shared, and an
implementation does only the step that differs.** For PDFs, the shared code
in `host::pages` does these steps for every renderer:

1. wraps the page in the content policy and strips `http-equiv` refreshes;
2. reads the page's own `@page` size and margin;
3. checks the size limit and that what came back is a PDF;
4. numbers the pages with `lopdf` when the renderer cannot;
5. embeds the source (`documents/formats/pdf/make.rs`).

The renderer only turns the finished document into bytes.

## The phone holds its vault

What the phone does with its own vault:

- **The service in the app.** `AppState` already builds a `Service` on the
  phone; it just never opened a vault. The phone shell now registers
  `create_vault` and `open_vault`, which move from `commands/desktop/vault.rs`
  to the shared `commands/vault.rs`. Its `bootstrap_local` finds the vault
  on disk the way the desktop's does.
- **The loops.** The scheduler, the jobs loop and the mail supervisor start
  in the phone's `setup`, from `crate::loops::start`, which both shells call.
- **The key.** It is kept by the phone so the vault opens by itself: the
  same arrangement as the desktop's "opens itself" switch, but in a store
  that background work can read.
  - On iOS: the Keychain, `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`.
  - On Android: wrapped by a non-biometric AndroidKeyStore AES key, in
    no-backup preferences.
  - The plugin calls are `vault_key_store`, `vault_key_recall` and
    `vault_key_forget`.
  - `Vault::set_key_in_keychain(true)` is set, as on the desktop. The idle
    timers stop forgetting the key, because the screen is guarded by the
    app lock (Face ID, a fingerprint or the passcode, `applock`). Right
    after a phone vault is made, the page turns it on
    (`appLock.turnOnForNewVault`), which asks the person once; saying no
    leaves it off, to be turned on in Settings.
- **Opening without the page.** The vault is opened, and unlocked if the
  key is kept, in the shell's `setup` (`phone::local::open_at_start`), not
  only when the page calls `bootstrap`. A background launch on iOS may never
  run the page's script, and background work needs the vault open.
- **Where things are kept.**
  - The vault lives in the app's data folder (`jatayu_vault::set_app_dirs`).
    On iOS that is Application Support, which the iPhone's own iCloud backup
    includes. That backup is the phone-only person's backup on an iPhone.
  - Android's own backup is capped at 25 MB per app, so Android has the
    phone-folder backup target (below).
  - The search indexes are rebuilt when missing.
  - The files folder the assistant writes documents into is `Jatayu` in that
    same data folder: `set_app_dirs` names it to
    `jatayu_core::files::disk::set_default_parent`, because an Android app
    has no `$HOME` for the desktop's `~/Jatayu`. A backup copies it under
    `files/` like a computer's.
  - Text in an SVG is drawn by resvg in Rust, with the phone's own fonts:
    fontdb finds none by itself on Android, nor on an iPhone, so
    `illustrate::svg` loads `/system/fonts` and `/System/Library/Fonts`.

## Work while the app is closed

A phone gives an app time in the background when the system decides, and
not otherwise. So:

1. **Catch up on open.** The scheduler and jobs loops already run whatever
   is overdue on their first tick after the process resumes. Opening the app
   wakes them at once (`Service::wake_scheduler`, `wake_jobs`).
2. **Anything at a known time is a scheduled system notification.** Reminders
   for events, tasks and plans come from the service's `phone_reminders`,
   which the remote path already uses. On a phone vault the shell asks its
   own service and schedules them (`phone::notify_shell`), with no computer
   to tell. iOS keeps the soonest 64. On Android this is new: `AlarmManager`
   plus a receiver that posts the notification.
3. **Background passes.** The OS calls the native background code. It sends
   `{kind:"pass", id, seconds}` over the background channel. The shell runs
   `jatayu_service::background::pass(service, budget)`, then answers
   `background_done`.
   - The pass wakes the scheduler, the jobs loop, the watches and the mail
     sync, and returns when everything has been quiet for a few seconds or
     the budget ends.
   - After each pass, and whenever the app goes to the background, the shell
     asks the system for the next wake (`background_schedule`), at
     `background::next_wake`. That is the soonest of a routine's next run, a
     sleeping watch's wake time, and half an hour from now for mail.
   - On iOS: `BGAppRefreshTask` (`app.jatayu.Jatayu.refresh`, about 30
     seconds), and `BGProcessingTask` (`app.jatayu.Jatayu.overnight`,
     needing power and network) for the longer overnight pass.
   - On Android: WorkManager, a one-off request at the next wake plus a
     periodic 30-minute one, and an overnight one constrained to charging.
4. **Keep going.** When a job (research, a project) or a routine is running
   and the app goes to the background, the shell has told the native side
   (`background_busy(label)`). It says so while the app is still in front
   (looking every 5 seconds), because iOS takes a continued processing
   request only from an app in front: the native side remembers the label
   and makes the request as the app resigns (`willResignActive`, Android's
   `onPause`), then lets it go when the app comes back.
   - iOS asks for a background task's grace period, and on iOS 26 or later
     submits a `BGContinuedProcessingTask`
     (`app.jatayu.Jatayu.keepgoing.<n>`), which shows its progress in the
     system UI.
   - Android starts a foreground service with a notification ("Jatayu is
     working on …") until the work ends.
5. **Notifications while in the background.** On a phone vault, a
   notification the service raises while the app is in the background is
   posted natively by the shell (`notice::phone::deliver`). The page's
   script may not be running to do it.

**What this cannot do.**

- An Android pass runs only while the app's process is alive. When the
  person swipes the app away, its process ends, and WorkManager's next job
  finds no runtime to call. It does nothing until the app is opened again.
- On iOS, the system decides how often the app gets time. It is often
  hours, and never sooner than asked.
- Nothing can react the moment mail arrives.

These limits are said once, in Settings → Notices on a phone vault.

## The native plugin (`jatayu-phone`)

The Rust side is `crates/jatayu-phone/src/*.rs`. Each method calls
`self.run("<command>", payload)`. Swift implements the command as a function
of that name on `PhonePlugin`; Kotlin implements it as an `@Command fun` of
that name on `PhonePlugin`. JSON is camelCase. Bytes cross as standard
base64 strings.

| Rust method | Command | Payload | Answer |
|---|---|---|---|
| `draw_page(DrawPage)` | `drawPage` | `{html, width, height?, scale, maxSide, maxPixels}` | `{png, width, height, contentWidth, contentHeight}` |
| `print_page(PrintPage)` | `printPage` | `{html, paperWidthMm, paperHeightMm, marginMm}` | `{pdf}` |
| `read_page(ReadPage)` | `readPage` | `{url, proxyPort, ready, last, withinMs}` | `{url, answer}` |
| `vault_key_store(name, key)` | `vaultKeyStore` | `{name, key}` | `{}` |
| `vault_key_recall(name)` | `vaultKeyRecall` | `{name}` | `{key: string \| null}` |
| `vault_key_forget(name)` | `vaultKeyForget` | `{name}` | `{}` |
| `watch_background(handler)` | `watchBackground` | `{channel}` | -- (messages below) |
| `background_done(id, ok)` | `backgroundDone` | `{id, ok}` | `{}` |
| `background_schedule(Wake)` | `backgroundSchedule` | `{at?: secs, overnight: bool}` | `{}` |
| `background_busy(label)` | `backgroundBusy` | `{label?: string}` | `{}` |
| `app_foreground()` | `appForeground` | `{}` | `{foreground: bool}` |
| `schedule_notifications(items)` | `scheduleNotifications` | `{items: [Later]}` | `{}` (Android now too) |
| `folder_pick()` | `folderPick` | `{}` | `{uri?: string, label?: string}` |
| `folder_put(uri, name, bytes)` | `folderPut` | `{uri, name, data}` | `{}` |
| `folder_get(uri, name)` | `folderGet` | `{uri, name}` | `{data: string \| null}` |
| `folder_list(uri, prefix)` | `folderList` | `{uri, prefix}` | `{names: [string]}` |
| `folder_delete(uri, name)` | `folderDelete` | `{uri, name}` | `{}` |

Background channel messages, native to Rust:

- `{kind:"pass", id, seconds}`: the OS gave time. Answer with `backgroundDone`.
- `{kind:"expired", id}`: the OS is taking the time back now.
- `{kind:"foreground"}` and `{kind:"background"}`: the app moved.

The folder commands are Android only. iOS answers them with an unsupported
error.

**Reading a site, natively.** `readPage` opens a site that refuses a plain
request in a web view nobody sees (`Reader.swift`, `Reader.kt`), runs its
scripts, and asks it `ready` every half second, then `last` when the time is
up. Unlike the pages below, it has the network, so it is held to the app's own
proxy on `127.0.0.1`, loopback included, and left without WebRTC and
WebTransport. It keeps nothing and grants nothing. An iPhone needs iOS 17, and
Android needs a WebView with proxy override, document-start scripts and
profiles, since one without profiles would share the app's cookies and storage
with the site; without them it answers `unsupported`. On Android the proxy
override is the whole app's, so it is on only while a page is read; the app's
own window is served by `shouldInterceptRequest` and never reaches it. Why
there is such a thing at all is
[pages-that-refuse.md](pages-that-refuse.md).

**Pages, natively.** Both phones hold the same locks the headless Chrome
does:

- **No page scripts.** iOS sets `allowsContentJavaScript = false`; Android
  sets `javaScriptEnabled = false`. The app's own measuring script runs in
  the client world on iOS. Android measures from `contentHeight` and the
  view's size.
- **No network.**
  - iOS: a `WKContentRuleList` blocks every `http`, `https`, `ws`, `wss`
    and `file` load, and the page is loaded with `loadHTMLString(_:baseURL:
    nil)`.
  - Android: `blockNetworkLoads = true`, `allowFileAccess = false` and
    `allowContentAccess = false`, and the page is loaded with
    `loadDataWithBaseURL(null, …)`.
- **The page's own content policy**, which the shared code writes, stays at
  the top of the page.
- **Drawing.** The view is `width` CSS px wide. The capture is `height`
  tall, or the content height, then fitted exactly as Chrome's `fit` does:
  scale 2 when `w*2` and `h*2` are both at most `maxSide` and their product
  is at most `maxPixels`; otherwise scale 1, with `h` cut to
  `min(maxPixels / w, maxSide)`.
  - iOS: `WKWebView.takeSnapshot`.
  - Android: `WebView.enableSlowWholeDocumentDraw()` (called in
    `MainActivity` before any web view exists), then `draw` into a bitmap.
- **Printing.**
  - iOS: `UIPrintPageRenderer` with the web view's `viewPrintFormatter()`,
    paper and printable rects from the millimetres, drawn into
    `UIGraphicsPDFRenderer`.
  - Android: `createPrintDocumentAdapter` driven without the dialog, through
    a helper in package `android.print`, which can reach the
    package-private callbacks.
  - Neither numbers pages or adds bookmarks. The shared code numbers the
    pages with `lopdf`. Bookmarks from headings are a desktop-only nicety.

## A folder on the phone as a backup target

`Destination::PhoneFolder { uri, label }` (in `jatayu-core/src/backup.rs`)
is a document tree the person picked: Google Drive, a USB stick, the phone's
own storage. `backup::target::Target::PhoneFolder` runs the same four verbs
through `host::folders::folder_access()`.

- `Settings → Backup` offers it on Android only, through a "Choose a
  folder" button (`folder_pick`).
- It keeps the persisted URI permission. If that permission is lost, the
  target says so: "Choose the folder again in Settings → Backup".

## OpenRouter in one tap, and never to a provider that trains

**The rule.** Every request Jatayu sends to `openrouter.ai` carries
`"provider": {"data_collection": "deny"}`, which OpenRouter defines as "use
only providers which do not collect user data".

- It is applied in one function, `jatayu_core::llm::openrouter::keep_private`,
  called on every JSON body whose address is OpenRouter's: the chat requests
  in `llm::CacheMarks`, pictures, speech and decisions.
- It overrides a `data_collection` of `allow` that anything else put there.
- The model lists Jatayu offers from OpenRouter come from
  `/api/v1/models?zdr=true`: models with at least one zero-retention
  endpoint, so the rule always leaves somewhere to send.
- Variants ending `:free`, which providers pay for with data, and `:batch`
  are never offered, and saving one is refused.
- There is no switch.

**Connecting.** OAuth with PKCE, through the existing redirect catcher
(`oauth_catch`):

1. The page asks the shell for a catch, and then
   `openrouter_connect_begin({callback})` for the authorisation address
   (`https://openrouter.ai/auth?callback_url=…&code_challenge=…&code_challenge_method=S256&state=…&key_label=Jatayu`).
   The callback's host is written as `localhost`, as OpenRouter's docs
   require.
2. It opens that address, waits for the code, and calls
   `openrouter_connect_finish({state, code})`. The service posts to
   `https://openrouter.ai/api/v1/auth/keys` with
   `{code, code_verifier, code_challenge_method:"S256"}`.
3. The service stores the key as the OpenRouter endpoint's key, reads the
   zero-retention model list, and fills every tier that is empty with the
   first preset found in the list:
   - Large: `anthropic/claude-opus-5.5`, `openai/gpt-6.2-sol`, `google/gemini-4-neon`
   - Medium: `anthropic/claude-sonnet-5.5`, `google/gemini-4-hydrogen`, `openai/gpt-6.1-terra`
   - Small: `anthropic/claude-haiku-5.5`, `openai/gpt-6-luna`, `deepseek/deepseek-v4.1-flash-1214`
   - Pictures: `google/gemini-nano-banana-3`

   Connecting again replaces the key and leaves chosen models alone.
   Settings → Models has "Use OpenRouter for everything", which sets all
   tiers.

**When the sign-in does not work (2026-12-24).** On an iPhone, OpenRouter's
bot check can refuse the sign-in sheet ("we couldn't verify your browser"),
and Jatayu cannot make it pass. So once sign-in has been pressed, setup and
Settings → Models offer two other ways (`models/OpenRouterSignIn.svelte`).
Choosing either stops the wait first, so nothing connects twice.

- **Sign in with your own browser.** `openrouter_connect_begin` with no
  `callback` leaves `callback_url` out of the address. OpenRouter then shows a
  one-time code (10 minutes, no `state`), which the person pastes;
  `openrouter_connect_finish` takes it with the `state` from begin, and reads
  the code out of a pasted address. A refused code keeps the sign-in, so
  another can be pasted.
- **Use an API key instead.** A key from `https://openrouter.ai/keys`.

Closing the iPhone's sheet now ends the wait at once, as cancelled
(`authSessionOpen`'s `onClosed` channel). An Android Custom Tab cannot say it
was closed.

**The account.** `openrouter_account()` reads `GET /api/v1/key`, and
`/api/v1/credits` when the key is allowed to read it. The page shows what is
left and an "Add credit" link to `https://openrouter.ai/settings/credits`.
A `402` from OpenRouter becomes "Your OpenRouter credit has run out. Add
credit at openrouter.ai/settings/credits."

**On the phone's setup wizard** (`onboarding/AiStep.svelte`), "Connect
OpenRouter" is the first choice, with one line: one account for every
model, and Jatayu only uses providers that don't keep or train on what you
send. The other providers stay where they were. On a phone, speech defaults
to the phone's own recogniser and voices.

## The interface

- `Bootstrap` gains `capabilities` (the host's `Capabilities`) and `local`,
  which is true when this shell holds the vault itself. Where the page used
  `mobileShell` to mean "the vault is elsewhere", it now reads
  `!app.boot.local`. Where it meant "the phone's layout", it stays
  `mobileShell`. Where it meant "this host cannot", it reads
  `app.boot.capabilities`.
- `Setup.svelte` on a phone: "On this phone" (create) and "From a computer"
  (connect). Creating needs a password, because it opens a backup on a new
  phone.
- Settings → Backup: "A folder on this phone" on Android.
- Settings → Notices on a phone vault: what runs while the app is closed,
  in three sentences.

## Not on a phone vault

- Driving a browser.
- Local models (speech, decisions, pictures).
- Tool servers started as programs (`stdio` MCP).
- Serving other devices: sharing, web access, MCP serving.
- Meeting notes.
- Instant reaction to new mail.

The service refuses each of these with a sentence that says so, and the
interface does not offer them.
