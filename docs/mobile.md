# Jatayu on a phone

The same application on Android and iOS, built by Tauri from the
same crate and the same `ui/`. This page is how it is put together, how to
build and test it, and the rules every change to the interface follows so
that it keeps working on a phone.

## What the phone app is

The phone can hold the vault itself, or leave it on a computer. Setup offers
both: **"Keep everything on this phone"** and **"Connect to a computer"**.
The design is in `docs/plans/phone-own-vault.md`.

**Connected to a computer.** The vault, its search index, the models, mail
sync, the routines and the briefs stay on the computer that holds the vault.
The phone pairs with it once -- Settings → Devices → Share on your network
there, a pairing link here -- and from then on every command the interface
runs goes to that computer over TLS, pinned to the certificate the link
named. Exactly what a desktop window looking at another computer's vault
already did (`crates/jatayu-app/src/remote.rs`).

**Its own vault.** The service runs inside the app, and the vault lives in
the app's data folder. The models come from one OpenRouter account, connected
in one tap. Every request to OpenRouter but speech asks it to use only providers
that say they do not collect your data, and there is no switch for that.
Mail is added with an app password (Gmail, iCloud, Yahoo) for now. A site
that refuses a plain request is opened out of sight in the phone's own web view
and read (iOS 17 or later; `docs/plans/phone-own-vault.md`). Background
work runs when the system gives the app time: it catches up when the app
opens, reminders are scheduled as system notifications, and the OS wakes the
app in the background (WorkManager on Android, `BGTaskScheduler` on iOS). A
pass also sends mail that is due, makes a backup that is due, and wakes the
feeds, downloads and practice; an episode nobody asked for waits for Wi-Fi
unless **Settings → Feed** says otherwise. A phone does not record meetings.
Nothing here syncs a vault between devices yet.

A phone that keeps its own vault can also **use Jatayu from another computer**
(Settings → Devices). Its own vault is then set aside: one flag in `phone.json`
(`own_vault_aside`), read where the phone asks whether it holds a vault, so
that everything else treats it as a paired phone. While it is set aside it
sends no scheduled mail, makes no backups and gives no reminders. **Go back to
this phone’s own vault** clears the flag; nothing is merged.

Not on a phone vault, and refused with a sentence that says so: driving a
browser; local models (speech, decisions, pictures); tool servers started as
programs (`stdio` MCP); serving other devices (sharing, web access, MCP
serving); meeting notes; and instant reaction to new mail.
Background limits are said once, in Settings → Notifications: on Android a pass runs
only while the app's process is alive, so swiping the app away stops it until
the app is opened again; on iOS the system decides how often the app gets
time, often hours apart; and nothing reacts the moment mail arrives.

What the phone has that the desktop's remote window does not: it reconnects
to the last computer it paired with when it starts, its interface is laid
out for a phone (below), and it does four things only a phone can -- sends
its own app usage to Screen time, enforces Screen time's limits on itself,
sends its health data to Health (an iPhone also saves workouts back to Apple Health), and adds the people in its address book to
Contacts (see "App usage, the focus guard, health data, calendars and
contacts" below). It can also ask for Face ID or a fingerprint before it
shows anything (`docs/plans/app-lock.md`). What it does not have: the tray,
OS-wide keys, the small windows that work over other applications, windows of
one app, serving a vault, the desktop's screen time collectors, recording a
meeting, wake word, voice typing into other apps. Talking to the assistant,
reading mail and articles aloud (Listen) and dictating are the phone's too,
with the computer's models: see "Voice" below.

**Files and links.** A phone has no save dialog, so everything that leaves the
app (an export, an attachment, copies of files, a page made into a PDF to
print) is written to a private folder of the app's cache and put up in the
system's share sheet (`handoff.rs`); Android's asks first whether to share, open
in another app or save to the phone, and its file provider hands out only that
folder. Those copies are removed when sharing is done, within ten minutes, or
when Jatayu locks. A file is picked with the page's own chooser. A link in a
message or story that asks for a new window opens the browser, and a `mailto:`
link Jatayu's composer: the vendored `wry` asks the new-window handler on both
phones, on Android only for a real tap. Jatayu is not yet in other apps' share
menus.

```text
crates/jatayu-app/
  src/lib.rs        the modules both shells have, and the desktop's behind
                    cfg(desktop); run() starts the shell this build is
  src/mobile.rs     the phone's shell: one window and the commands a remote
                    client needs (the desktop's is src/desktop.rs). A module
                    both shells have keeps what is the phone's in a `mobile`
                    file beside it: commands/, guard/, state/, events/,
                    remote/, voice/, listen/, dictation/
  src/logging/      where the log goes: standard output, or logcat
  src/remotes.rs    paired computers; on Android the token is in the app's
                    private storage (tokens.json), not a keychain
  src/phone/        the phone's own half: phone.json, the sync with the
                    computer, the phone_* commands of its settings page
                    (platform/ is what differs between Android and iOS)
  src/applock/      Face ID or a fingerprint before the app shows anything
  gen/android/      the Android project, committed: manifest, MainActivity
                    (the screen's edges and the keyboard, told to the page)
crates/jatayu-phone   the plugin that reads and applies on the phone: app
                      usage, the focus guard, health data, the app lock's
                      prompt (a module each in src/, android/ Kotlin, ios/
                      Swift); called from Rust only
crates/jatayu-vault   set_app_dirs: where a platform with no $HOME keeps
                      settings
crates/jatayu-server  `speech` is a default feature the phone turns off
```

## Building and running on Android

One-time, on Ubuntu, without root:

- Android SDK in `~/Android/Sdk` with an NDK, platform 36 and build tools
  (`sdkmanager --install "ndk;28.2.13676358" "platforms;android-36"
"build-tools;36.1.0" platform-tools emulator`), and an emulator image
  (`"system-images;android-36;google_apis;x86_64"`).
- A JDK (not just a JRE) -- an unpacked Temurin under `~/.local/share/jdk/`
  is found by the environment script.
- `rustup target add aarch64-linux-android x86_64-linux-android`.
- Firebase, for push notifications (FCM): `terraform output` in
  `infra/firebase/` prints the settings, and the build reads
  `JATAYU_FIREBASE_APP_ID`, `JATAYU_FIREBASE_API_KEY`,
  `JATAYU_FIREBASE_PROJECT_ID` and `JATAYU_FIREBASE_SENDER_ID` from the
  environment. Without them the app builds but cannot register for pushes.

Then, every time:

```sh
. scripts/android-env.sh                  # SDK, NDK, JDK, node, cargo on PATH
cd crates/jatayu-app
cargo tauri android build --debug --target x86_64 --apk     # the emulator
cargo tauri android build --debug --target aarch64 --apk    # a real phone
adb install -r gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

A debug build is signed with the debug key and installs straight over USB or
`adb`. The interface is built into it (`npm run build` runs first), so a
change to `ui/` needs a rebuild to show on the phone; for quick work on the
interface use the browser check below.

**A real phone.** A debug build works, but its library carries its debug
information (over 500 MB). For a phone, build a release and sign it -- with
the debug key while testing, so it installs over USB with no keystore of its
own (a real signing key is a decision for publishing, and an app signed with
one key cannot be updated in place by one signed with another):

```sh
cargo tauri android build --target aarch64 --apk        # ~13 min, 94 MB unsigned
BT=~/Android/Sdk/build-tools/36.1.0
APK=gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
$BT/zipalign -f -p 4 $APK /tmp/aligned.apk
$BT/apksigner sign --ks ~/.android/debug.keystore --ks-pass pass:android \
  --key-pass pass:android --out jatayu.apk /tmp/aligned.apk
adb install -r jatayu.apk        # USB debugging on, or `adb pair` for wireless
```

The phone needs Android 8.0 or later, and to reach the computer: the same
Wi-Fi, or Tailscale on both, with Settings → Devices → Share on your network on
the computer listening on an address the phone can reach.

**The emulator**, headless, with nothing on the desktop's screen or
speakers:

```sh
avdmanager create avd -n ky_pixel7 -k "system-images;android-36;google_apis;x86_64" -d pixel_7
emulator -avd ky_pixel7 -no-window -no-audio -gpu host -no-boot-anim &
adb shell wm density 480     # a 360 px wide phone; `wm density reset` after
```

**A vault to pair with**: `scripts/phone-test-vault.sh` makes a throwaway
vault with something in every app and serves it with a pairing link, all
under `~/.cache/jatayu-phone-test/testserver` so nothing touches your own vault or
settings. On the emulator, `adb reverse tcp:7397 tcp:7397` makes the link's
`127.0.0.1:7397` this machine's. The password is `phone-test-pass`.

**Logs**: `adb logcat -s Jatayu` is the shell's own log (`logging/android.rs`);
`adb logcat | grep RustStdoutStderr` is everything else the process printed.

**Driving the app's webview from a script**: Playwright attaches to it over
adb -- `const [device] = await _android.devices(); const page = await (await
device.webView({ pkg: 'app.jatayu.Jatayu' })).page()` -- and from there
it is an ordinary page: evaluate, screenshot, locators. A real touch is `adb
shell input tap X Y` at the element's centre times `devicePixelRatio`;
Android's back button is `adb shell input keyevent KEYCODE_BACK`.

## The phone layout

One question decides it, asked of the screen: is it narrow (under 640 px), or
short and not wide (a phone on its side)? `lib/phone/phone.svelte.ts` answers it as
`phone.on` for script and `data-phone` on `<html>` for CSS. It is the screen's
question, not the shell's: a phone's browser on web access gets the same
layout. Which shell commands exist is `mobileShell` in `lib/api.ts`, a
separate matter (the mock takes `?mobile` to stand in for it).

### The frame

- **Top bar** (`TopBar.svelte`): the open app's header, under the status bar.
  After the button that opens the sidebar's drawer -- or the way back, on a
  page opened over a list -- are the name of the place, the search, what can be
  done there with the main thing last, and whatever is playing. See "The top bar
  is the app's header" below.
- **Bottom bar** (`BottomBar.svelte`): four apps the person chose and More.
  More opens every app, Settings and Lock, and "Edit bar" to choose the four
  (`lib/phone/phonebar.svelte.ts`, kept on the device) and drag them into
  order. The tab that is open, pressed again, goes back a page, and from the
  app's own page to its top. It steps aside while the keyboard is up.
- **Sidebar**: always folded on a phone, so it is a drawer from the left
  edge, opened by the top bar's button or a drag in from that edge, closed by
  choosing a row, tapping the scrim, dragging it back, or back
  (`lib/shell/drawer.ts`). The drag opens it only where the button is and
  nothing is open to go back from: otherwise the same drag goes back.
- **The assistant** opened over an app covers the screen down to the bottom
  bar, which stays; its close button, back, or the app's own tab in the bar
  put it away. Its own app (Assistant) opens on a conversation -- the last
  one, else a new one -- and back shows the list of them.
- **Back**: Android's back button, or on an iPhone a swipe in from the left
  edge, closes whatever is topmost (`back` in `lib/phone/phone.svelte.ts`). On
  a swipe the page follows the finger (`lib/ui/back-swipe.ts`), with what it was
  opened over showing underneath, and goes the rest of the way or comes back
  when the finger lifts. A page is a box laid over the whole of its list
  (`position: absolute; inset: 0`), or the stage's own content, or something
  that covers the screen itself; a sheet, a menu and the drawer are not pages
  and close as they are. A sandboxed frame (a mail body) takes touches for
  itself and the page behind never hears of them, so one that fills the
  screen needs a strip laid over its left edge, as wide as `SWIPE_EDGE`, for
  the swipe to begin on. Steps inside one page (a question of an interview, a
  folder in a folder) are each gone back over with `stepsOnBack`, which is told
  how deep the page is.
- **Settings** takes the stage, as on the desktop.

### Rules for every app

**Everything for a phone goes under `data-phone`.** In a component,
`:global([data-phone]) .thing { ... }`; in app.css, `[data-phone] .thing`.
Nothing a phone needs may change how the desktop looks: the check below
compares desktop screenshots before and after.

**The top bar is the app's header.** An app draws no header of its own on a
phone. It says what its header holds, and the top bar draws it:

```ts
import { inTopBar } from "../lib/ui/topbar.svelte";

inTopBar(() => ({
  title: "All inboxes",
  detail: "9 unread",
  actions: [
    {
      id: "compose",
      label: "Compose",
      icon: "pencil",
      primary: true,
      run: compose,
    },
    {
      id: "filter",
      label: "Filter",
      icon: "filter",
      on: narrowed,
      menu: filterMenu,
    },
    {
      id: "sync",
      label: "Sync now",
      icon: "refresh",
      busy: syncing,
      run: sync,
    },
  ],
}));
```

Call it while a component sets up. The function is read as state, so the bar
follows whatever it reads; `null` says this component has nothing on screen
just now, and the newest component that has something has the bar. A screen
that says nothing gets its app's name. A pane -- one of several an app swaps
under one heading -- has no bar of its own: it adds its buttons to its page's
with `alsoInTopBar(() => [...actions])`. `lib/ui/topbar.ts` has every field with
what it is for; these are the rules:

- **Title and detail** are what the desktop's header says: where this is, and
  how much is in it. Short: the detail is the first thing cut. While a filter
  narrows the list, the detail says which ("High priority · 3 tasks").
- **Actions** go in order of importance. The bar has at most three controls,
  the search, the ⋯ and the pair of chevrons counting for one each, however wide
  the screen: a row of six round icons is six guesses. The rest are rows of the
  ⋯ menu by themselves, so nothing needs to be left out, and the ⋯ is filled
  while one of them is in force. One at most is `primary` -- what people open the
  app to do -- and it is first in the list. When it starts something new it is
  the screen's one filled button (`isFilled`) and is drawn last, at the edge a
  thumb reaches, after the ⋯. Rare things go in `more`, which is only ever the menu; the
  thing's own right-click menu will do, as rows that repeat an action are left
  out.
- **One button for everything that narrows or orders a list**: an action
  `filter`, with `on` while something is in force and a `menu` with a row to
  clear it. Not a row of chips under the bar.
- **`views`** for other ways to see the same place (day, week, month; unread,
  all, saved): the title opens them. **`step`** for a screen that is one day,
  week or month of many.
- **At most one strip under the bar**, and only one that tells people
  something at a glance and that they move through all day -- mail's tabs with
  their counts, a board's columns. Everything else starts with the content.
- **A line to add something by** is tucked away (`class="tucked"` in app.css,
  with `class:out` while it holds something) and the primary action focuses
  it. The focus has to happen in the press itself, or a phone does not raise
  its keyboard.
- **What went wrong** with something done from the bar is `problem`, a sentence
  drawn under it: an error at the foot of a form is out of sight of the Save
  that caused it. The desktop's copy on the page goes inside `{#if !phone.on}`.
  While a save is running the way back is `disabled`, or its answer comes to
  nobody.
- **The search button** is drawn where the app has something to search
  (`AppModule.search` in `lib/apps.ts`). Elsewhere its room goes to the
  actions, and "Find a command" to the ⋯ menu; `search: false` does the same
  for a screen that needs the room.
- The desktop's own header goes inside `{#if !phone.on}`, or takes
  `desktop-only` when something is bound to what is in it. Delete the phone
  rules for what a phone no longer draws.

`TodoView.svelte` is the worked example: the header, the capture line and the
filters were half the screen.

**The action pane.** What can be done with the thing that is open -- an
email, an article, a task -- or with the things that are ticked is in one
place in every app: `<ActionPane {spec} label="Actions for this task" />`.
It draws the same strip of icons everywhere, straight above the item on a
desktop, and on a phone floating at the foot of the screen, where it takes the
app selector's place until the item is closed. People find a button by where
it is, so an app never draws a strip of its own:

- **The order is fixed**: back (a desktop's; a phone's is in the top bar),
  listen, the main action, voice, the rest, ⋯. A slot the item has no use for
  is left out of the spec and drawn dimmed, so nothing after it moves.
- **One word.** The main action says its `word` ("Reply", "Join call"); the
  others are icons, and the label is the tooltip and what is read out. An action
  with the same meaning has the same icon and id in every app: `delete` is
  `trash`, `done` is `tick`, `schedule` is `clock`, `edit` is `pencil`,
  `open` is `link`, `share` is `share`.
- **`main`** is the one thing somebody opens it to do; `variants` are other
  ways to do that same thing, under its chevron.
- **`voice`** is the item's own speaking where it has some (Mail's reply);
  otherwise `askByVoice()`, which opens the assistant on it.
- **`title`** and `detail` are what is open, on a desktop, where the page does
  not say it: the pane is then the only row over it. On a phone the top bar has
  them.
- **`actions`** go in order of importance. A few are drawn (`MOST`: five beside a
  page, three on a phone, listening and voice among them), what deletes never,
  and the rest are in the ⋯ with the rows of `more`, so nothing is lost. The
  item's right-click menu will do for `more`: repeats are left out. On a phone
  the ⋯ also asks the assistant about the item.
- **Ticked things**: `selected` is how many, `back` clears them.
- On a phone the item's `inTopBar` then has only `back`, and a title where the
  page does not say its own name.
- Forms are not items: a Save and a Cancel stay with the form, and in the top
  bar on a phone.

The assistant's round button is only beside the app selector, so an open item's
bar has the whole width. The bar floats, so the page runs under it. What scrolls ends with
`--fab-clear` of room; what is pinned to the foot of a page stands
`--bar-clear` above it. `scripts/action-pane.test.mjs` fails on a toolbar
drawn anywhere else.

**The list bar.** What is over a list -- which part of it is shown, which
week, narrowed how, in what order -- is one bar in every app:
`<ListBar {spec} />` with a `ListBarSpec` (`lib/ui/list-bar.ts`). Beside a
pointer it is drawn over the list; on a phone the page says
`inTopBar(() => toTopBar(spec))` for its list, and the same spec is the top
bar, so the two never drift apart:

- **The order is fixed**: title and its line, the step (‹ Today ›), the views,
  then Filter, Sort, the layout, the app's few others, ⋯, and the main action
  last. Slots with nothing in them are left out: a list bar has no thumb to
  train.
- **`views`** are ways to look at the same list -- categories, shelves,
  ranges, pages. Chips beside a pointer, next to the title where the pane is wide
  enough and on a second line where it is not; the title's menu on a phone. A view with a `menu` stands for more than fit as chips (Mail's
  More); a phone's title menu lists its rows in its place.
- **`filter`** is one menu, whatever narrows it; **`active`** is what is in
  force, each with its way out. They are the Filter button's badge, chips
  beside a pointer, and the line under the title on a phone. No toggles,
  dropdowns or chip rows of their own.
- **`sort`** says the current order and holds grouping too.
- **`layout`** is one icon: list, board, covers, grid.
- **`main`** is what is most done from the list, not "add" by rule (Feed's is
  Mark all read). Rarely used things go in `more`.

Search stays in the top bar. `scripts/list-bar.test.mjs` fails on an app's
list that draws a filter row, a dropdown, a view switch or toggles of its own.

**A list and what was opened from it.** A desktop app shows them side by
side; a phone shows the list, then the opened thing over the whole screen.
`details` in `lib/phone/phone.svelte.ts` keeps one flag per app: call
`details.open('<section>')` when the person opens something from the list,
give the opened thing's `inTopBar` a `back` that calls
`details.close('<section>')`, and render one or the other when
`details.isOpen('<section>')` says so. `App.svelte` makes back close it. With
`back` the bar has no drawer button and no search button: the room is the
page's actions' (a page that is itself a list, a folder in a folder, asks for
the search with `search: true`). A page that says its own name in large type
leaves `title` out, and the way back says where it goes.

A layer that covers the top bar -- a full-screen viewer, a sheet -- is outside
all this and has a header of its own, with `PhoneBack` or a close button in it.

**Back closes layers.** Any sheet, dialog, picker or editor that opens over
the screen calls `closesOnBack(() => open, () => (open = false))` while it
sets up, so Android's back button closes it rather than leaving the app.

**The screen's edges.** Anything laid against an edge pads itself by
`var(--safe-top)`, `--safe-bottom`, `--safe-left`, `--safe-right`: the status
bar, the gesture bar, a notch. The frame already does; a full-screen layer of
an app's own has to.

**Fingers, not a pointer.**

- Controls at least 44 px tall where there is room, never under 32; the
  check reports anything under 24.
- Nothing only on hover. A row's actions that appear on hover are always
  shown on a phone, or are in its long-press menu (`contextmenu` -- Android
  fires it on a long press, and `lib/ui/longpress.ts` raises it on iOS, whose
  webview does not).
- No keyboard hints (`<kbd>` is hidden on a phone, and a `title` with a
  shortcut is never the only label).
- Inputs at 16 px or more, or iOS zooms the page into them (app.css does
  this for `input`, `textarea` and `select`).
- `.phone-only` and `.desktop-only` show or hide a whole element.

**One column.** Side panels, inspectors and second columns stack below, open
as a sheet, or become a page of their own with a way back. Toolbars go in the
top bar; nothing scrolls sideways except a strip meant to (tabs, a row of
covers).

**Shared files.** `app.css`, `App.svelte`, `TopBar`, `BottomBar`, `Sidebar`,
`phone.svelte.ts` and `api.ts` hold the frame. A change to one of them is a
change to every app; make it deliberately, not as part of one app's pass.

### What a finger does

A finger drags rows, pages, lists, sheets, pictures and the drawer, and they all
start alike. So each gesture is one shared part in `ui/src/lib/ui`, and **one touch
has one owner**: the first to be sure takes it (`takeTouch` in `finger.ts`) and
the rest let go. Write no touch listener of your own. If none of these fits, build on
`followFinger` and take the touch.

| To | Use |
| --- | --- |
| Do something to a row by swiping it | `SwipeRow` |
| Fetch again by pulling a list down | `use:pullToRefresh` |
| Go to the next day, month, story or tab | `use:swipeBetween`, where there is a ‹ and a › |
| Put a sheet or a full-screen layer away by dragging it down | `use:dragToClose`; `Sheet` and a long menu have it already |
| Send off something passing, like a toast | `use:swipeAway` |
| Look closer at a picture that is part of something | `pictures.show([...], index)` |
| The same in a viewer of your own | `use:pictureGestures` |
| Change the size of something with two fingers | `use:pinch` |
| Put a list in order | `use:reorder`, with a `.grip` on each row |
| Pick something up and put it elsewhere | `use:holdDrag` |
| Read a chart | `use:scrub` |
| Ask what can be done with a row | `oncontextmenu` and `menu.show`: a long press |

- **A gesture is never the only way.** Everything it does has a button or a row in
  a menu, for anybody who does not find it, cannot do it, or is on the desktop.
- **The screen's left edge goes back.** A touch in its first 24 px (`SWIPE_EDGE`)
  is left alone by everything else.
- **A touch that a part inside wants is not the page's.** A slider, a field, a
  strip that scrolls sideways, selected text and a chart win over the page
  turning. Something else dragged sideways says so with `data-sideways`, and
  something dragged up and down with `data-drags`.
- **HTML's `draggable` is a mouse's.** On a phone it takes the long press and
  loses the finger: write `draggable={x && !phone.on}`.
- **Nothing is hovered.** A browser leaves the `:hover` look on the last thing
  tapped. `scripts/touch-hover.mjs` rewrites every `:hover` as the styles are
  built, so that on a touched screen (`data-touch` on `<html>`) it means “while
  pressed”. Write `:hover` as ever.
- **The app is not zoomed, what is in it is.** In the app's own shell a pinch does
  nothing to the page; in a phone's browser it still does, which is how some
  people read. Pictures, documents and hours zoom by themselves.
- **`touch-action` is in app.css**, for the class each part puts on. It says which
  drags the browser keeps, and has to be there before the finger comes down.

`scripts/gestures.test.mjs` holds the rules (how far, how fast), and
`scripts/phone/gestures.mjs` makes the gestures with real touches in Chromium:

```bash
node ui/scripts/phone/gestures.mjs            # all of them
node ui/scripts/phone/gestures.mjs --only mail,player
node ui/scripts/phone/gestures.mjs --only mail/attachment-pinched-and-closed
```

The gestures are in `scripts/phone/gesture-cases.mjs`, a list for each app. A case
says where it starts (`from: 'mail/thread'`, a screen of `check.mjs`), does it, and
answers what went wrong, or nothing. `--url` takes a dev server already running and
`--at-once` how many pages are open together (4): on a slow computer fewer, because
a page that draws late looks like a gesture that did not take.

**`SwipeRow`** wraps one row of a list: `<SwipeRow toRight={...} toLeft={...}>`.
Each side offers up to two `SwipeAction`s (`lib/ui/swipe.ts`): a short swipe does
the first, a long one the second, and what letting go would do is drawn
behind the row, in the action's colour, filling in once it is far enough. Give
`goes: true` to an action that takes the row out of its list, so the row
leaves the way it was swiped; without it the row comes back. On a desktop
`SwipeRow` draws its children and nothing else.

- **A swipe is never the only way.** Everything it does is in the row's
  menu as well (a long press on a phone), for anybody who does not find it and
  for the desktop.
- **Offer only what makes sense where the row is.** Not "Archive" in the
  Archive, not "Trash" in Trash, nothing that cannot be undone ("Delete
  forever"), nothing in a list of things still being written or sent.
- **No swiping while rows are picked**, or while a row is being edited: pass
  `disabled`.
- A drag up or down is the list's, and a touch in the strip at the left edge
  is a swipe back; neither is taken.
- Keep the colours to the theme's tokens: success for done or filed, danger
  for removal, info for read state, warning for later.

**`pullToRefresh`** goes on the element that scrolls: `use:pullToRefresh={{ refresh }}`.
Pulled down from the top, the list follows at half the finger's pace and an
arrow turns above it; let go past the threshold and it spins until the promise
`refresh` returned settles. So `refresh` must return the promise of the real
fetch, not start it and answer at once, and it should do what the screen's own
refresh button does. A list with nothing to fetch, or a scroller shared with
something a pull would fight (a map, a canvas, a list inside a list), is left
without it. An empty list is pulled too: give it to the box drawn in the list's
place, with the class `empty-pull` (app.css), which scrolls on a phone and is not
there on a desktop. Look at the result: the scroller's offset parent has to be
positioned, and the scroller must not be the only thing clipping its parent.

## Checking it

```sh
cd ui
node scripts/phone/check.mjs --apps mail          # one app: 3 sizes x Chromium and WebKit
node scripts/phone/check.mjs                      # everything
node scripts/phone/check.mjs --desktop --out /tmp/before   # before a change...
node scripts/phone/check.mjs --desktop --out /tmp/after    # ...and after
python3 scripts/phone/compare.py /tmp/before /tmp/after
```

`check.mjs` opens each app on the mock backend at three phone sizes (360 x
780, 393 x 852, 412 x 915) in Chromium -- Android's webview -- and WebKit --
the iPhone's -- runs the scenarios in `scripts/phone/scenarios/<app>.mjs`
to reach each screen, keeps a screenshot of each, and reports: anything cut
off by the screen's edge or scrolling sideways, the end of a list that cannot
be scrolled clear of the bottom bar, a dialog's backdrop short of the window,
words read through other words (a layer the page shows through: run it with
`--theme dusk` too, where most of them are), page errors (all of these fail the
run), controls under 24 px and controls covered by something else (reported). Add a
scenario for every screen an app has: the list, an item opened, its editor,
its dialogs and menus, an empty state. `helpers.mjs` has `barAction`,
`barView` and `menuRow` for what is in the top bar, wherever there was room to
draw it.

Overflow is measured against the screen's width, not the window's: a phone's
browser lays a page wider than its screen out wider and zooms out to fit, and
`innerWidth` grows with it. Such a page fails as "laid out wider than the
screen by ..." naming what widened it, shown or not -- the usual culprit is
something placed `absolute` inside a scrolling strip whose own box is not its
containing block (a hidden live region at the end of a toolbar was one).

On a busy machine the dev server cannot keep up with a page load per screen;
serve a development build instead -- `NODE_ENV=development npx vite build
--mode development --outDir /tmp/ky-dist && npx vite preview --outDir
/tmp/ky-dist --port 5491` -- and pass `--url http://localhost:5491`. Without
`NODE_ENV` the build is a production one and has no mock (it fails every
screen with "could not start"). The scenarios that reach into a store
(`import('/src/lib/...')`: Files, Money and a few of the shell's) need the
dev server, which serves the sources.

Smoothness is for the emulator (below), but a list's scrolling can be
compared in Chromium first: the mock takes `?longjournal[=N]` for a journal
long enough to fling, and a CPU throttle of 20x
(`Emulation.setCPUThrottlingRate` over CDP) shows what a phone shows -- 6x
hid the journal's jank that the emulator found.

The mock's clock is stopped at one moment and its shuffles are seeded, so two
runs show the same screens; young Jatayu, the assistant's bird, is animated
and is the one thing that always differs.

Then on the emulator, the real Android webview: build, install, pair with the
test vault, and `node scripts/phone/android-sweep.mjs` goes through every app
with real touches -- each app's home, its first item opened and back, a fling
of its list timed frame by frame, the drawer, the keyboard, turning the phone
and leaving the app for 15 seconds -- and reports startup time and memory.

The app lock has a script of its own, since it answers the system's prompt:
`adb shell locksettings set-pin 1234`, then `node
scripts/phone/android-applock.mjs --long`, then `adb shell locksettings clear
--old 1234`. It does not go through Playwright, which tells a page it is
attached to that it is always on screen.

## Where it stands

Checked on the emulator (Android 16, x86_64) with a debug build, paired over
TLS with a test vault served from this machine:

- every app opens from the bar or More, renders inside the screen's edges,
  and an item opened from a list closes again on back (the sweep);
- the typed assistant streams its reply (1.4 s with a stand-in model), and a
  spoken turn goes the whole way round -- heard, answered, spoken back;
- the keyboard keeps the field in sight and the bar out of the way; turning
  the phone; leaving the app and coming back reconnects;
- scrolling at 48-60 fps on the emulator's software renderer, the journal
  included (it was 10 before its list stopped being virtualised on a phone);
  first frame about 1.3-2 s, interface ready about 9-10 s, 200 MB;
- the phone's own half (expected to be verified with the recipe in "Testing
  it on the emulator" below): usage access granted, apps launched with adb
  arrive in the test vault's Screen time under the emulator's name; a limit
  naming Chrome's package covers Chrome within a second of it opening, with
  the guard's notification showing and the service back after a reboot, and
  after the app was swiped from Recents (the restarted guard still blocked
  the app); the debug build's seeded day of Health Connect records arrives
  in a source of its own in Health, and a second sync adds nothing.

And in the browser check: all 579 scenarios at three phone sizes in Chromium
and WebKit, with the desktop's screens compared before and after.

Not yet known, or not done:

- **A real phone.** Nothing has run on hardware: the microphone and speaker
  (the emulator's do not reach this machine; voice was tested with a clip as
  the microphone), real performance, the gesture bar and notches. Android 8.0
  is the minimum: a Nexus 5X or 6P (8.1) qualifies, a Nexus 5 (6.0) does not.
- **iOS** on hardware, and a spoken turn there -- see below.
- **Android pushes through FCM via the relay.** A closed Android app is told
  through Firebase Cloud Messaging, sealed for the phone and passed on by the
  project's relay (see "Notifications" below). An iPhone is pushed to through
  Apple (APNs) the same way; an iPhone built with its owner's own key can be
  pushed to directly. Calls ring an iPhone with CallKit (VoIP pushes) and an
  Android phone with a full-screen call notification.
- **Adding files from the phone** (Files' Add, a picture in the composer)
  uses the webview's own file chooser, which has not been tried on Android.
- **Size.** The release library is 87 MB, the APK 89 MB: the whole service
  crate is linked in, and a phone that keeps its own vault runs it. A phone
  that is only a remote client runs none of it. Trimming that to what a
  remote client needs is a job of its own.
- **Landscape** was checked app by app on each app's first screen; a few
  deeper screens on their side are untested (the journal with its month
  unfolded leaves little room for the list).
- **The guard on a real phone.** Phones whose makers stop background
  services hard (the "battery" permission is what the settings page offers
  against it) have not been tried, nor has Health Connect as the Play app on
  Android 9 to 13.
- **Syncing after the app is swiped away.** Swiping Jatayu out of Recents
  ends its process (Tauri exits when its activity is destroyed). Android
  restarts the guard's service by itself, and it goes on enforcing the
  limits it was last given, but nothing is sent to the computer, and no new
  limits arrive, until the app is opened again.

## Icons

Every icon comes from the SVGs in `crates/jatayu-app/icons/` and `make icons`
(see the Makefile for what goes where). For the phones:

- **Android** has an adaptive icon in three layers, named in `icons.json`:
  `icon-android-background.svg` (the midnight, filling the 108dp canvas),
  `icon-android-foreground.svg` (the wing alone, inside the 66dp circle no
  launcher's mask cuts into) and `icon-android-monochrome.svg` (the wing as
  one flat shape, which Android 13 tints for themed icons). The legacy
  square and round icons are made from the same layers. Android 12's splash
  screen draws the launcher icon on `@color/jatayu_midnight`
  (`res/values-v31` and `values-night-v31`).
- **iOS** is above, under iOS.
- **The web version** (over the tailnet) has `ui/public/`: `icon-192.png`
  and `icon-512.png` come from `make icons`; `favicon.ico` is the 48px
  render saved at 16, 32 and 48, and `apple-touch-icon.png` (180px) and
  `icon-maskable-512.png` are `icon-ios.svg` flattened onto `#161a4d`, made
  once by hand the way the iOS set is.

## The keyboard

Jatayu has its own keyboard on both phones: a Swift keyboard extension
(`gen/apple/JatayuKeyboard`) and an Android `InputMethodService`
(`jatayu-phone/android/.../JatayuKeyboardService.kt`, in its own `:keyboard`
process). The keys are where the phone's own are and look like them, and type
with the computer out of reach; voice, Rewrite and Ask are in the bar over
them.

- **The keys.** Copied from the phone's own keyboard on purpose, so nobody
  learns a new one: Gboard's arrangement, sizes and colours on Android
  (`KeyboardLayouts.kt`, `KeyboardPad.kt`; the phone's own palette from
  Android 12), and iOS's on an iPhone (`KeyboardLook.swift`,
  `KeyboardKeys.swift`; the flat rounded keys from iOS 26, the shadowed ones
  before). Both have the symbol layers, capitals at the start of a sentence,
  caps lock, a repeating Delete, two spaces for a full stop, the cursor on the
  space bar, and Return named for what it does. There is no autocorrect, no
  suggestions and no swipe typing.
- **The bar.** Ask, Rewrite and Undo are capsules and the microphone a circle,
  of what the keys are made of and in line with their edges. Their icons run
  from blue through violet to pink (`KeyboardGlint`; `glint` on Android), and
  the circle fills with the same while it listens. When there is something to
  say, the words take the buttons' place.
- **Setup.** The person turns the keyboard on in the phone's settings; the app
  does the rest. Each time it connects or comes to the front it looks
  (`jatayu-app/src/phone/keyboard.rs`), and a keyboard that is on and has no
  token for this computer gets one: a keyboard-only child token
  (`POST /v1/keyboard/token`) that reaches only writing help and
  `/v1/dictation`. The phone's full token never leaves the app. Settings →
  Keyboard & voice shows what is done and what is left,
  and asks for the microphone, which the keyboard uses under the app's
  permission and cannot ask for. _Remove_ there holds until the person sets it
  up again. Revoking the phone also revokes its keyboard; a keyboard whose
  token is refused forgets it, and the app makes another.
- **Where it is kept.** On iOS the connection is in the App Group's defaults
  and the token in its keychain; on Android both are in the app-private
  `keyboard.json` (excluded from backup and device transfer). An iPhone
  extension signed without the App Group finds nothing and says it was never
  set up, so the release checks the signature before it uploads
  (`scripts/check-ipa-extensions.sh`).
- **A phone with its own vault** has no computer to listen or write, so its
  keyboard only types.
- **Using it.** Dictate streams 16 kHz audio over `/v1/dictation`; Rewrite
  sends the selection (or the text before the cursor) to `rewrite_selection`;
  Ask sends the spoken instruction to read-only `ask_assistant`. All three
  send bounded text around the cursor as context, and have Undo. Rewrite and Ask
  show a preview before inserting anything. What is dictated goes in the field
  as it is said, as marked text (`InField`; composing text on Android), and the
  written-up text takes its place; a request to Ask stays in the bar. Pressing a
  key or moving the cursor leaves the words as they are and stops the
  dictation. Ask never sees Money, Health, Files or
  Screen time.
- **iOS microphone.** iOS gives a keyboard extension no microphone of its
  own. A web page inside one can have it, under the app's permission, so a
  `WKWebView` too small to see captures it with `getUserMedia` and passes PCM
  to Swift (`KeyboardMicrophone.swift`). Apple promises none of this: if no
  sound comes it is tried once more with a fresh page, and then the keyboard
  says so. It needs Full Access; plain typing does not.
- **Privacy and locks.** Context is sent only when a button is pressed and is
  not stored by the keyboard itself. The vault keeps keyboard requests in the
  writing tools' history as it keeps other writing help: the instruction and
  result (and the selection or transcript), while an Ask turn's prompt -- which
  carries the bounded context -- is part of that assistant conversation's
  history. AI and context are off while the phone is locked, and in private
  fields. The keyboard extension's App ID,
  `app.jatayu.Jatayu.JatayuKeyboard`, needs the App Group; build notes are in
  `gen/apple/project.yml`, and the iOS job in `platforms.yml` compiles it with
  XcodeGen.
- **Private fields.** In a field that is nobody's business but the person's the
  keyboard only types, and says so: nothing is heard, read from the field or
  sent, and what was under way stops when the cursor moves into one. Both
  phones go by one rule (`KeyboardPrivacy.kt`; `isPrivate` in
  `KeyboardViewController.swift`): a password field; any field that opens on
  digits, since a code, a PIN or a card number is often no more than a number
  or telephone field; and one that says what it holds. On iOS that is its
  content type (a password, a one-time code, any part of a bank card). Android
  passes on no such thing, so there it is the words in the field's hint, label
  or name (English only), an app asking not to be learned from, which
  incognito tabs do, or one asking for no microphone. iOS puts its own
  keyboard over passwords, telephone numbers and card numbers, and tells ours
  neither the placeholder, nor that a tab is private, nor, on a web page,
  what a field holds: a page's code field with letter keys looks like any
  other (tried on iOS 26.5). A field that says nothing about itself cannot be
  known for private on either phone, which is why nothing is sent before a
  button is pressed.

## Voice

Talking to the assistant on the phone is the desktop's own voice transport
(`crates/jatayu-app/src/voice`, `audio`) on the phone's microphone and
speaker -- cpal over AAudio, echo cancelling and noise suppression in sonora
-- with the session running on the computer. `RemoteClient::voice_open`
opens it over one WebSocket, `/v1/voice` (`crates/jatayu-server/src/voice.rs`):
microphone audio up as 16 kHz PCM, the voice's audio and the session's events
down. The computer's models hear and speak; the phone needs none. A desktop
window looking at another computer's vault talks the same way now.

A phone can use its own instead: "On this phone", in Settings → Models, chooses
the recogniser and the voice Android or iOS comes with, for this phone alone. The session still runs on the computer, which asks the phone
to hear or say each piece over the same socket
(`crates/jatayu-server/src/engine.rs`). On Android the engines are
`SpeechRecognizer.createOnDeviceSpeechRecognizer` and `TextToSpeech`'s offline
voices (`Speech.kt` in `crates/jatayu-phone/android`); on an iPhone,
`crates/jatayu-apple-speech`. See `docs/plans/platforms-and-builtin-speech.md`.

What differs from a session at the computer (`Service::voice_open_remote`):
the device needs the agent scope; nothing of the computer's desktop is offered
(the person is not at it); what is heard is never checked against the owner's
recorded voice; and a change asked for aloud is asked about rather than taken
as approved, as on a call.

On Android the app asks for the microphone the first time it is wanted
(`window.JatayuMic`, `MainActivity.kt`), and hands cpal the Java VM and the
application's Context at startup (`mobile::android_context`) -- without that
cpal panics opening the microphone. AAudio needs Android 8.0, which is the
app's minimum.

A phone that keeps its own vault runs the session itself, with the phone's own
speech or a cloud engine. It has no Silero, so turns are found by WebRTC's small
detector (`speech/rnnvad.rs`), which finds sentences as well as the computer's
does and takes noise for speech more often.

### Reading aloud and dictating

Listen (a mail thread's spoken summary, one email read as written, an
article, a brief) and dictation are the desktop's transports too
(`crates/jatayu-app/src/listen`, `dictation`: `listen_start`, `listen_pause`,
`listen_resume`, `listen_skip`, `listen_speed`, `listen_stop`,
`dictation_start`, `dictation_stop`, `dictation_cancel`, the same commands and
channels), on the phone's speaker and microphone, with the session on the
computer (`RemoteClient::listen_open`, `dictation_open`) and the phone's own
voice and recogniser when "On this phone" chooses them. The phone has one
microphone and one speaker to share, so they refuse one another as on a
desktop, in the same words: listening refuses while talking or dictating,
dictation while talking, and talking while dictating; starting a conversation
or a dictation stops what is being read. A phone has no meeting to record, so
that is the only refusal it lacks.

### With the phone locked

A conversation, a reading and a dictation go on when the screen locks or
another app is in front, and end only when stopped or when they end by
themselves. Each system keeps the app going in its own way, and only while
sound is being made or heard. A reading left paused for a minute gives the
phone back (`Rest` in `audio/engine.rs`), and takes it again when it goes on:

- **iOS** has `UIBackgroundModes` = `audio` (`Info.ios.plist`, and the
  generated `gen/apple/jatayu-app_iOS/Info.plist` it is merged into). An app
  with an active audio session is not suspended, so its connection to the
  computer stays up: `audio/platform/ios.rs` makes the session active
  (`PlayAndRecord`, or `Playback` for a reading) while any engine runs and
  deactivates it when the last stops, after which iOS may suspend the app as
  usual. A phone call or another app's audio interrupts the session; cpal
  stops its stream and, when the system says it may resume, activates the
  session again and restarts the stream. A call that does not say so leaves it
  stopped until the person starts again. No other background mode is declared.
- **Android** has `AudioService` (`crates/jatayu-phone/android`), a foreground
  service of type `microphone|mediaPlayback` with a quiet ongoing notification
  ("Talking to Jatayu", "Reading aloud", "Listening to you") that opens the
  app, and a partial wake lock of at most three hours. Without a foreground
  service Android takes the microphone from an app that is not in front and may
  freeze it. `audio/platform/android.rs` counts the engines that hold the
  microphone and the speaker and, through the plugin's `audioHold`, asks for
  the service with only the types needed: `microphone` when the microphone is
  open and `RECORD_AUDIO` is granted, `mediaPlayback` for the speaker. Two
  overlapping engines keep it until the last ends. If Android refuses (a start
  from the background, a permission missing) it is logged and the app goes on
  as before, which is until the screen locks.

Podcasts and recordings are played by the phone's own player (`AVPlayer`,
Media3's `ExoPlayer`), not by the page: a paused page is suspended within
seconds and never hears the Play of a headset or the lock screen. The shell
keeps their progress, goes on to the next and minds the sleep timer while the
page sleeps. See [plans/native-player.md](plans/native-player.md).

What is playing, a podcast or a page being read aloud, stands in a strip over the
bottom bar (`PhoneStrip.svelte`): its name, play or pause, and closing it once it
is paused; a tap on it opens the player. It is 52 pixels high, `--bar-clear`
counts it while it is there, and nothing of it is in the top bar. It is away
while the page on the screen is of the thing that plays, which has its own play
and pause (`on-screen.svelte.ts`).

In Jatayu opened in a phone's browser or from its home screen there is no such
permission to ask for, and an iPhone may still suspend the page. The page says
it plays and records (`navigator.audioSession`), and a conversation cut off
while it was out of sight is started again, once, when it is seen
(`ui/src/lib/voice/voice-resume.ts`).

This needs a real phone to test: an emulator and a simulator neither lock the
way a phone does nor keep an app's process as one does, and a foreground
service's limits (Android 14's, in particular) are the phone's own. Start a
conversation, a reading and a dictation in turn, lock the phone, wait a
minute, unlock: the sound went on, and the words dictated are there.

### A session on the lock screen

A workout or any other [session](design.md#sessions-step-by-step) under way is
on the lock screen: a second Live Activity on an iPhone, an ongoing
notification on Android (channel "Sessions", with "Rest is over" for the sound
at the end of a rest). Neither needs the app running or a signal. The shell
hands over the cards from the current step on, the native side moves through
them as buttons are pressed and queues each press, and the shell sends the
queue to the vault at once while it runs, else at the next start, foreground
or background pass. A press leaves the queue only when the vault has answered.

A button runs for an instant, and the phone then puts the app back to sleep
with the press unsent. So an iPhone is asked for time
(`ProcessInfo.performExpiringActivity`, as the file is in the widget extension
too, which may not name `UIApplication`), up to 25 seconds or until the queue is
empty, and Android for a short pass as soon as there is a network
(`Background.soon`). The connection the app fell asleep with is taken for dead
and a new one opened (`RemoteClient::woke`), one sending may take 15 seconds,
and one that fails is tried again after 1, 2, 4, 8, 15, 30, 60 and 120. A page
opened before the vault has answered asks for what is queued
(`phone_sitting_presses`), shows it as done and sends it too; sent twice, a press
counts once.

Inside the app the strip over the bottom bar stands for the session
(`SessionStrip.svelte`), and the pane takes the whole screen.

| | Buttons on a set | On a rest | On a timed step | On a question |
|---|---|---|---|---|
| iPhone (iOS 17) | reps − and +, Done | +30 s, Skip rest | +1 min, Next step | Answer, which opens the app |
| Android | Done, one rep fewer, Skip | Skip rest, +30 s | Next step, +1 min, Skip | Answer, which opens the app, and Skip |

The end of a rest is the phone's own alarm: the card goes to the next step and
says so aloud, unless the app is on screen. On an iPhone nothing can run then,
so the activity goes stale and draws the next card. Android rings it to the
second because the app may set exact alarms (`USE_EXACT_ALARM`, and
`SCHEDULE_EXACT_ALARM` up to Android 12), which reminders use too; Google Play
allows that to apps with a calendar or timers, and asks which it is. The first
session shown on a phone asks to send notifications, if nothing has yet. With
"What notifications show" set to hide everything, a card says only "Session in
progress" and "Step 3 of 15", with the picture of any session. An iPhone starts the activity only while the app is in front,
and neither phone can be started on from the computer: that takes a push the
relay does not carry. A phone's browser has none of this. The plugin's five
commands are in [plans/phone.md](plans/phone.md).

### Testing voice

```sh
. scripts/android-env.sh
JATAYU_BIN=... scripts/phone-test-vault.sh &          # a vault to pair with
# choose its models: a recogniser and a voice on this computer, and a model to
# answer (a stand-in that streams a fixed reply is enough), over the server's
# local socket with save_model_settings / set_model_key / save_agent_settings
node ui/scripts/phone/android-voice.mjs
```

`android-voice.mjs` starts a new conversation, taps the microphone (allowing
it if Android asks), and passes when the clip's words appear as what was said,
a reply comes back, and the voice bar goes through Speaking and back to
Listening. An emulator's microphone hears this machine only fitfully -- its
host-audio switch (`adb emu avd hostmicon`) lets a second or two through and
stops -- so a debug build takes the clip as its microphone's recording
(`voice/test_microphone.rs`); everything after the microphone is real. Nor
does the emulator's speaker reach this machine reliably, so whether the reply
is heard is a check for a real phone.

To give an emulator audio at all without touching this machine's speakers or
microphone: two PipeWire null sinks (`pactl load-module module-null-sink
sink_name=ky_emu_out`, and `ky_emu_in`), and the emulator started with
`PULSE_SINK=ky_emu_out PULSE_SOURCE=ky_emu_in.monitor ... -audio pulseaudio
-allow-host-audio`. The headless emulator (`-no-window`) is built without
PulseAudio, so for audio run the windowed one under `xvfb-run` with `-gpu
swiftshader_indirect`.

### Testing the phone's own speech

```sh
. scripts/android-env.sh
cd crates/jatayu-app/gen/android
./gradlew :tauri-plugin-jatayu-phone:connectedDebugAndroidTest
```

`SpeechDeviceTest.kt` has the phone say a sentence into a file and its own
recogniser read it back, so it needs no sound and no microphone, and the
headless emulator will do (a Google image: the engines are Google's). Let a
newly started emulator settle first. For its first few minutes it is busy
setting itself up, and the voice then answers later than `Speech.kt` waits.

## iOS

The same remote client, from the same crate and `ui/`: everything cfg(mobile),
`set_app_dirs`, the phone layout, and the checks above (WebKit is iOS's
engine). The device token is in the keychain (keyring's `apple-native`), not
a file as on Android. `gen/apple/` is the Xcode project, committed as
`gen/android/` is.

What is the iPhone's own:

- **Privacy texts**, in `crates/jatayu-app/Info.ios.plist`, which the iOS
  build merges in last: the local network (iOS refuses it quietly without a
  text), the microphone, the camera that a file picker's "Take Photo" opens
  (an app with no text for it is killed), and the photo library a file
  picker's "Photo Library" reads. The build merges the Mac's `Info.plist`
  too, first, so the iPhone's microphone text wins over its "never leaves
  this Mac".
- **Edge to edge** (`mobile::edge_to_edge`): WKWebView insets its content by
  the safe area by itself, and the page pads itself with `env()` as well, so
  the page was 96 points short with a band of nothing under the bar of apps.
- **The audio session** (`audio::session`): iOS starts an app able to play
  and not to record, and cpal leaves the category to the app, so an engine
  takes PlayAndRecord while it runs.
- **Background audio**: see "With the phone locked" under Voice.
- **The keyboard's extra row** (WKWebView's form-navigation bar, the arrows
  and Done above the keyboard) is off: `disableInputAccessoryView` on the main
  window in `tauri.conf.json`, which Tauri turns into wry's input accessory
  view builder, answering no view. With Done gone, tapping outside a field
  blurs it, and `mobile/ios.rs` sets the web view's scroll view to
  `keyboardDismissMode` interactive, so dragging the page down closes the
  keyboard as it follows the finger. The setting does nothing on a desktop.
- **The keyboard** is noticed from `visualViewport`, looked at again once it
  has finished sliding in; iOS scrolls the field into sight itself.
- **Long press**: WKWebView fires no `contextmenu`, so `lib/ui/longpress.ts`
  raises one from a half-second hold.
- **The icon** is `icons/icon-ios.svg`, the tile alone and full bleed,
  flattened onto its midnight (iOS draws the corners; the App Store refuses
  alpha). `make icons` makes it, on a Mac. The launch screen is the same
  midnight.

### Building and running in the simulator

One-time, on a Mac:

- Xcode, then `sudo xcodebuild -license accept && sudo xcodebuild
-runFirstLaunch` (until first launch has run, every `simctl` call waits on
  it), and a simulator runtime: `xcodebuild -downloadPlatform iOS` (8 GB).
- `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`, the Tauri CLI,
  XcodeGen and CocoaPods (`brew install xcodegen cocoapods`).
- `cargo tauri ios init` only to make `gen/apple` anew. It runs `brew reinstall
libimobiledevice` when it thinks that is missing, which can relink
  Homebrew's OpenSSL; `brew link --force openssl@3` puts it back.

Then:

```sh
cd crates/jatayu-app
cargo tauri ios build --target aarch64-sim --features drive     # ~15 min first time
xcrun simctl boot "iPhone 17"
xcrun simctl install booted "gen/apple/build/arm64-sim/Jatayu.app"
SIMCTL_CHILD_JATAYU_DRIVE=$HOME/.cache/ky-drive.sock \
  xcrun simctl launch booted app.jatayu.Jatayu
```

A release build, not `--debug`: its build tree is a third the size (3 GB
against 10), and a debug Rust tree next to a release one has filled a disk.
The simulator shares this machine's network, so `scripts/phone-test-vault.sh`'s
link to `127.0.0.1:7397` works as it is.

**Driving it**: Playwright cannot reach WKWebView, so a build with `--features
drive` runs JavaScript sent over the socket `JATAYU_DRIVE` names (passed into
the simulator as `SIMCTL_CHILD_JATAYU_DRIVE`): `node ui/scripts/drive.mjs
'return document.title'`, or `import { drive }` from a script. The same works
for the Mac app. Screenshots: `xcrun simctl io booted screenshot shot.png`.
Two things that look like failures and are not: `xcrun simctl privacy booted
grant microphone app.jatayu.Jatayu` terminates the app, as iOS does when
a permission changes; and an app in the background is suspended, so nothing
sent to it is answered until it is in front again.

### Where it stands

Checked in the simulator (iPhone 17, iOS 26.3), paired over TLS with the test
vault served from the same Mac: pairing from the setup screen and the token in
the keychain; every app opening from the bar or More with no page errors and
nothing wider than the screen but the strips meant to scroll; long press;
the safe areas round the Dynamic Island and the home indicator; dark mode;
starting again goes straight back to the computer; back from the background,
the next call answers at once.

Not yet: hardware (an Apple developer account to install it), a spoken turn
(it needs a computer with speech models to pair with), a phone on the same
Wi-Fi rather than this machine's loopback (which is when iOS asks about the
local network), and signing for TestFlight.

The phone's own half on an iPhone was written on Linux, where no Swift for iOS
compiles. The plugin's Swift and the speech crate's are compiled by the iOS job
of `platforms.yml`, and have not been run. The three Screen Time extensions and
the entitlements have never been built: their first build on a Mac is the first
check they get, and Screen Time's parts need a real iPhone besides (below).

## App usage, the focus guard, health data, calendars and contacts

Five things only the phone itself can see or do, which the vault then has like
everything else, whether a computer keeps it or the phone does:

- **App usage** -- which apps were in front, from when to when -- sent to
  Screen time as a device of its own: the phone's maker and model (or "An
  iPhone"), or the name set under Screen time → settings → This phone.
- **The focus guard** -- Screen time's limits enforced on the phone: an app
  out of time is covered by a screen that says why, as the browser extension
  does for websites.
- **Health data** -- Health Connect's on Android, HealthKit's on an iPhone
  (including medications/dose events and workout routes/elevation) -- sent to
  Health as a source of the phone's own (Health → Sources → Connect Health
  Connect / Connect Apple Health). An iPhone also writes one thing: the
  workouts done in Jatayu, to Apple Health (`WorkoutRecorder.swift`; a live
  session from iOS 26, a saved workout before that; those done on the computer
  are found in the vault afterwards; a switch under Sources). Android writes
  nothing to Health Connect.
- **Calendars** -- the ones already on it, iCloud, Google, Exchange or kept on
  the phone only, chosen in setup or under **Add a calendar**, and read-only in
  Jatayu (`Calendars.swift`; `Calendars.kt` over `CalendarContract`). An
  Android phone connected to a computer sends them while the app runs; one with
  its own vault also in the background. See `docs/plans/iphone-calendars.md`.
- **Contacts** -- the phone's address book (`ContactsContract` on Android,
  `CNContactStore` on an iPhone), added to the Contacts shelf to start keeping
  in touch from: Settings → Keeping in touch → **Contacts on this phone**, off
  until it is turned on, and never written back. Three plugin commands:
  `contacts`, `contactsAllow` and `contactsRead`. See
  `docs/plans/phone-contacts.md`.

`docs/plans/phone.md` is the contract. The plugin `crates/jatayu-phone`
(Kotlin in `android/`, Swift in `ios/`) reads and applies, and never talks to
the computer; the shell (`crates/jatayu-app/src/phone`) syncs over the
connection the app already holds -- 20 seconds after it starts, every ten
minutes while it runs, and whenever it comes back to the front. A phone that
keeps the vault itself hands the same data to its own service, while the
vault is unlocked. On iOS, a
phone paired with a computer also requests background passes about hourly
(and wakes on HealthKit changes), uploading calendars and Health while the
app is closed when the system allows and the phone is unlocked; the pass is
bounded and resumes a headless connection without unlocking the computer's
vault or attaching a session. Android keeps about ten days of usage events, Health
Connect's change tokens last 30 days, and HealthKit's anchors and an
iPhone's activity data stay on the phone, so a missed wake loses nothing. What was turned on, and
where usage and health reading had got to, is `phone.json` in the app's
private settings. Pairing with another computer starts both over for that
computer (a week of usage, 30 days of health data) -- once they are turned
on again: a new pairing turns app usage and Health off, since the person
agreed to send them somewhere else. If the computer deleted
the phone's Health source (or bound it to another device), the phone stops
sending, turns Health off and says so; turning Health on again binds a new
source and sends the last 30 days. A source paused on the computer is sent
nothing until it is resumed there, and the page says so (the next sync
somebody asks for -- Sync now, coming back to the app -- notices it resumed); turning Health off
on the phone pauses it there, so the computer does not report it as gone
quiet, and turning it on again resumes it. A renamed phone's usage goes
under the new name from the rename on; what was sent before stays under
the old one, and an empty name is the phone's own again.

### What each phone does

|               | Android                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | iPhone                                                                                                                                                                                                                                                                                                                                                |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **App usage** | Rebuilt from `UsageStatsManager`'s events into runs of each app in front (never the launcher, System UI, the keyboard or the installer), under the label the launcher shows. An app in front for hours is sent whole: each read hands the next the start of whatever was still open.                                                                                                                                                                                                                                                                                                       | iOS 26.4's `DeviceActivityData`, which says how long each app was used in an hour, not when: only hours that are over are sent, each hour's apps laid end to end from the top of the hour in bundle-id order, so the hour's total is the sum of its apps. Only with the data-access entitlement and grant -- see below.                               |
| **The guard** | A foreground service ("Focus guard is on") looks at the app in front once a second while the screen is on, counts this phone's use of each limit's **Apps**, and covers an app out of time with a screen saying what is limited and why, with "Start a 15-minute session" when the limit allows one. Starts again after a reboot, and after the app is swiped from Recents. Keeps the app's process from being frozen while the app is in the background (Home), so syncing goes on there; once the app is swiped away, the guard goes on but nothing syncs until the app is opened again. | Screen Time does it: each limit gets "Choose on this iPhone…" (Apple's picker; what is chosen is known to that iPhone only), and the system shields the choice at the limit's daily minutes, days and hours, through the `JatayuMonitor` extension, whether the app runs or not. Sessions are not enforced; at most 20 limits with a choice.          |
| **Health**    | Health Connect (part of Android from 14; the Play app on 9-13), read with a change token per record type, the last 30 days the first time. A record changed on the phone takes back what was sent for it and is sent again; a ride's or swim's distance is filed as cycling or swimming, not walking.                                                                                                                                                                                                                                                                                      | HealthKit, with an anchored query per type, the last 30 days the first time. Medications/dose events use per-object authorization on iOS 26 (chosen separately); workout routes and elevation are read with their own anchored query. Background delivery observes a few low-volume types and wakes a bounded pass; routes are skipped in background. Workouts done in Jatayu on the phone are saved to Apple Health; Jatayu does not read its own back. |

A limit's **Apps** are package names on Android (`com.instagram.android`)
and bundle ids on an iPhone; the limits editor offers the ones Screen time
has seen. The browser extension enforces a limit's websites, Android its
apps, an iPhone its own choice -- each counting its own device's use.

### Notifications

The app shows its notifications through the system -- iOS's
`UNUserNotificationCenter`, Android's `NotificationManager` -- in front or
behind, never as a toast in the page. A closed app is told by push: on an
iPhone through Apple (APNs), on an Android phone through Google's Firebase
Cloud Messaging (FCM), both through the project's relay. iPhone calls ring
with CallKit through PushKit VoIP pushes; Android calls ring with a
full-screen call notification. `docs/plans/phone-notifications.md` is the
contract.

- **The phone** (`crates/jatayu-phone`, `Notifications.swift` and
  `Notifications.kt`): the plugin is the notification centre's delegate
  (`tauri-plugin-notification` is not loaded on a phone: its delegate shows
  nothing for a push). In front a notification still shows; the same
  identifier twice inside 15 seconds shows in the list only. A tap stores the
  address (`/?notice=...`) for `take_opened_notification`, and is sent live as
  the event `phone://notification-opened`. `vendor/tao`'s app delegate passes
  Apple's token (or refusal) to the plugin as notifications named
  `JatayuDidRegisterForRemoteNotifications` and
  `JatayuDidFailToRegisterForRemoteNotifications`.
- **The shell** (`src/phone/notify_shell.rs`): the switch is on by default and
  kept in `phone.json`. With it on, the permission granted and a computer
  connected, the phone registers with Apple or Firebase and tells the computer
  (`add_app_phone`) when the token changed, a day has passed or the computer
  is another one; off, it is taken off the computer's list and nothing is
  shown. The system's question is shown only by turning the switch on.
- **How a closed iPhone is reached.** A build made with a relay's address
  (`push-relay.txt`, docs/relay.md) registers with it and nobody sets
  anything up. What the computer sends is sealed for that phone, and the
  `NotificationService` extension opens it there: neither the relay nor Apple
  can read it. Calls use a second registration for the PushKit VoIP token
  (`platform: "ios-voip"`), so they ring with CallKit.
- **How a closed Android phone is reached.** The app registers its FCM token
  with the relay (`platform: "google"`); the relay sends Google an FCM data
  message and the app opens the sealed payload. Calls are a data message
  whose payload kind is `call`, shown as a full-screen ringing notification.
- **Without a relay**, the person makes a key once, for their own computer: on
  developer.apple.com, Certificates, Identifiers & Profiles, Keys, **+**,
  tick **Apple Push Notifications service (APNs)**, download the `.p8` file
  (it can be downloaded once), and enter it in Settings with its Key ID and
  the Team ID. Apple can read what is sent this way. Without either, a phone is
  listed as waiting for the key and everything goes on as before.
- **iPhone calls need no extra Apple setup.** The app needs the `voip`
  background mode (already in its `Info.plist`); PushKit VoIP pushes use the
  same Apple push key as other notifications.
- **What notifications show**, chosen on the phone: the message; the message,
  with only the title for private ones (mail, health, money, accounts; the
  default), over a phrase of Jatayu's own ("New message.", "Needs your
  answer.", "Reminder." or "Open Jatayu to read this."); or only "Something
  new in Jatayu." Over Apple with a key of one's own, private words are never
  sent, whatever is chosen. An Android phone has the same three, for what it
  posts itself as for what is pushed to it. No notification is left with an
  empty body; docs/relay.md says what each of the general sentences means.
- **Reminders and events with the computer off.** Both apps schedule the next
  three days of event reminders, deadlines, medication doses and task reminders
  that go to the phone with the system itself. An iPhone tells the computer
  which it holds, so that they are not pushed as well; an Android phone is
  pushed them as before, and shows each once, by key and moment. A dose on a
  paired phone begins "If you haven’t taken it yet.". The list is made again as
  the app opens and every few minutes while it is open. An Android phone says
  what it has scheduled too, and is told within about a minute of anything
  finished, moved or deleted since (`withdraw_phone_reminders`), if it can be
  reached. An iPhone cannot be: there, something finished or moved on the
  computer still shows at its old time until the app has been opened again. In
  quiet hours an
  event's reminder makes no sound; a muted calendar, or the Calendar app
  switched off, gives the phone none. Apple tells nobody that an app was
  deleted until something is pushed to it, so a reminder held by a phone whose
  app was deleted is not sent elsewhere, for three days at the most.
- **The App ID** `app.jatayu.Jatayu` needs the **Push Notifications**
  capability (Certificates, Identifiers & Profiles, Identifiers). The
  entitlement `aps-environment` is `development` in
  `gen/apple/jatayu-app_iOS/jatayu-app_iOS.entitlements`; Xcode's export
  signs a build for TestFlight and the store with `production`. The phone
  tells the computer which of Apple's two services its token is for (the
  provisioning profile's entitlement; none, as in TestFlight, is production;
  the Simulator is development, and gets no pushes).
- **What Android calls do:** a call is a full-screen ringing notification
  (gone after 45 s), not a system call screen. Answering brings the app
  forward; ending or declining in the system UI ends the call. Android 13
  and later ask for the notification permission once.

### Permissions, and how they are granted

Turning a feature on asks for what it needs; the settings page shows what is
still missing, each a button to the system's page for it.

Android:

- **Usage access** (Settings → Apps → Special app access → Usage access):
  app usage, and the guard, which counts from the same events.
- **Display over other apps** (Special app access → Display over other
  apps): lets the guard bring its screen up over another app. A foreground
  service alone may not start an activity from the background; without this
  the guard posts a notification instead.
- **Notifications** (Android 13 and later, the system's dialog): the guard's
  ongoing notification, and Jatayu's own.
- **Battery** (optional; the system's dialog, or App info → App battery
  usage → Unrestricted): keeps phones that stop background services hard
  from stopping the guard. From Android 12 it is also an exemption Android
  may want before it lets the guard back into the foreground when it starts
  it again by itself; refused, the guard stays off until the app is opened
  or the phone restarts.
- **Health Connect**: its own permission screen, opened when Health is
  turned on. Any one type allowed is enough to sync; what is not allowed is
  simply not read.
- **Calendars** (`READ_CALENDAR`, the system's dialog): asked when somebody
  chooses to use the calendars on the phone. Read only.
- **Contacts** (`READ_CONTACTS`, the system's dialog): asked when contacts are
  turned on. Refused for good, the page says where in the phone's settings to
  allow it. Google Play's Data safety form has to say that contacts are read.
- **Android 15 and later, an APK installed from a file** (downloaded, or
  opened from Files) cannot be given usage access or display over other apps
  until App info → ⋮ → **Allow restricted settings** has been tapped -- the
  system's pages show the switch greyed out until then. An `adb install` is
  not restricted.

iPhone:

- **Screen Time** (FamilyControls, asked once by the system): the guard,
  and app usage. In a build with the data-access entitlement the same
  question asks for access to the data as well -- all or nothing, as far as
  anyone has reported -- and only one app on a phone can hold that at a
  time: granting it to another takes it from this one.
- **Health**: HealthKit's own sheet for the standard types (including workout
  routes); Apple Health medications use their own per-object authorization
  ("Choose medications…"), because putting that type in the standard request
  can fail it. iOS never tells an app what it was allowed to read, only that
  it asked; types refused simply read as empty. The screen is locked or
  protected data unavailable: background passes skip quietly and retry.
  When a later version reads a kind of data the sheet has not offered yet,
  syncing goes on with the rest, and Health → Sources says there is more to
  choose. Saving workouts is asked for separately, the first time there is one
  to record, with reading workouts on the same sheet, so that a watch's record of
  the same one is seen and not doubled; refused, nothing is written and the
  session goes on. `authorizationStatus` can say `sharingDenied` of an app that
  only ever asked to read, so `WorkoutRecorder.allowed` asks HealthKit whether
  anything is left to ask before it calls that a refusal. A locked phone
  seals Health, so a workout that ends then is saved later.

  How one ends is the vault's to say (`workout_shell.rs`), and Apple Health is
  told as often as that changes. One left alone is saved after 45 minutes with
  nothing pressed, or 15 with everything done, and saved again in its place, or
  taken away, if it turns out to have been finished later or thrown away. A
  session taken up again with "Resume workout" in Health replaces the first
  record of it. With nothing left to do, a live recording is paused, so what it
  measured is kept however late Finish is pressed. It is paused too when the
  session has left the front and the vault cannot be asked, or has not heard yet
  of what was pressed with no connection, which it has a day to do. A workout in
  Health's logger is recorded from its first set. Another app's record wins only
  when it covers at least half of ours. The session needs no background mode of
  its own: Apple's sample for an iPhone, *Building a workout app for iPhone and
  iPad*, has `processing` and no other, and `workout-processing` is a watch
  app's. Not tried on a real iPhone: whether it goes on behind a locked screen,
  whether HealthKit collects anything during a pause, and whether it takes an end
  earlier than that pause; if it does not, the workout is saved without what was
  measured.
- **Calendars**: iOS asks once, when somebody chooses to use the calendars on
  the iPhone. Refused, it never asks again: the page says so and opens the
  iPhone's Settings. From iOS 17 it is full access that is asked for, since
  the lesser one can only add events; Jatayu only reads.
- **Contacts**: iOS asks once, when contacts are turned on, and from iOS 18 lets
  somebody choose only some people; those are the ones that come. App Store
  Connect's privacy answers have to say that contacts are read.

### The iPhone build: entitlements and extensions

What an iPhone build needs beyond the app itself, all in `gen/apple`:

- **Entitlements**, kept by hand in
  `jatayu-app_iOS/jatayu-app_iOS.entitlements`: HealthKit with an empty
  `com.apple.developer.healthkit.access` (no clinical records; saving workouts
  needs no key of its own) and
  `com.apple.developer.healthkit.background-delivery` for observer wakes, push,
  time-sensitive notifications, and the App Group `group.app.jatayu.Jatayu`, where the key to
  sealed notifications is kept for the extension below. Screen Time's --
  `com.apple.developer.family-controls` and
  `com.apple.developer.family-controls.app-and-website-usage` -- are **left out** until Apple grants
  "Family Controls (Distribution)" for `app.jatayu.Jatayu` and its three
  extensions (`.Monitor`, `.Shield`, `.ShieldAction`): without that grant no
  TestFlight or App Store build can carry them. Each extension still has
  them in its own folder's `.entitlements`. The App ID for each build must
  also have the HealthKit background-delivery capability enabled and its
  provisioning profile regenerated before an archive can be signed.
- **`NotificationService`** in `project.yml`, embedded in the app: opens a
  sealed notification before iOS shows it. Its App ID,
  `app.jatayu.Jatayu.NotificationService`, needs the App Group. Its bundle id
  and team are its own in `project.yml`: change them there to build the app as
  yours. Without `NotificationService.appex` the plugin does not use the relay.
- **Three Screen Time extension targets** in `guard.yml`:
  `JatayuMonitor` (DeviceActivity's monitor: shields and clears the choices
  on schedule), `JatayuShield` (draws the shield: "Time's up" and the
  limit's name) and `JatayuShieldAction` (its button closes the app).
  `project.yml` does **not** include that file, on purpose, until the grant
  above. Without
  `JatayuMonitor.appex` the plugin offers neither the guard nor app usage,
  and never asks Screen Time (`screenTimeInBuild` in `PhonePlugin.swift`).
  None has `_iOS` in its name: Tauri sets the app's bundle id and team on
  the first build configuration list whose name holds `_iOS`. Each
  extension's team comes from `APPLE_DEVELOPMENT_TEAM` in the build's
  environment.
- **The team**, `bundle.iOS.developmentTeam` in `tauri.conf.json`: without
  it the archive has no team, and Xcode's Organizer cannot upload it.
- **iOS 16** at least: `bundle.iOS.minimumSystemVersion` in
  `tauri.conf.json` and `deploymentTarget` in `project.yml`.
- **`Info.ios.plist`**, merged over the generated Info.plist: the privacy
  texts (calendars', contacts', and Health's read and write texts, the second for the
  workouts saved),
  `ITSAppUsesNonExemptEncryption` (false, so no build asks about export
  compliance), and `UIApplicationSceneManifest`. An app built with the iOS 27
  SDK that has not adopted scenes is killed at launch; tao adopts them for
  any manifest (`vendor/tao`, which also fixes the crash upstream's scene
  setup had, and hands Apple's push token or refusal to the plugin), and `UIApplicationSupportsMultipleScenes` is false so an iPad
  opens one window, the only one the app makes.

`cargo tauri ios build` never runs XcodeGen, and the Xcode project
(`jatayu-app.xcodeproj/project.pbxproj`) is generated from `project.yml`.
After changing `project.yml`, on the Mac (then take back what it does to
`jatayu-app_iOS/Info.plist`, which the Tauri CLI writes):

```sh
cd crates/jatayu-app/gen/apple
xcodegen generate          # rewrites the pbxproj from project.yml
```

and commit the regenerated project with it. The app extension `JatayuLive`
holds two Live Activities: a session's (`SittingWidget.swift`, sharing
`jatayu-phone/ios/Sources/SittingActivity.swift` with the plugin and the app
target, as below) and the conversation's. The conversation's Live Activity
is (`gen/apple/JatayuLive`, drawn by WidgetKit;
iOS 16.2 and later), embedded in the app like NotificationService and sharing
`jatayu-phone/ios/Sources/LiveVoice.swift` with the plugin and the app target.
`NSSupportsLiveActivities` is in `Info.ios.plist`. Adding it changed
`project.yml` but not the pbxproj, which is generated on the Mac: run
`xcodegen generate` there before the next build, or the app has no extension
and no Live Activity. The iOS job in `platforms.yml` builds the extension, the
only place its Swift is compiled in CI. Once the Screen Time grant has
come, put its entitlements back and `include: [guard.yml]` at the top of
`project.yml` first.

**Building on a Mac with Xcode 27** needs Node 22.12 or later (the
interface's build) and rustup's `llvm-tools` (in `rust-toolchain.toml`;
swift-rs uses its `llvm-objcopy` to keep the Swift plugins' entry points
visible to the linker). After adding `llvm-tools` to a tree already built
without it, delete `target/aarch64-apple-ios/release/{build,.fingerprint}/`
for `tauri`, `tauri-plugin-*`, `jatayu-phone` and `jatayu-apple-speech`, so
their build scripts run again; not `cargo clean --target`, which takes the
whole of `target/` with it.

**To TestFlight.** Every `publish` run of the release workflow builds,
signs and uploads it, as does its `testflight` input on its own (a `draft`
run does not) (see that job's comment for the secrets: an App Store Connect
key with the Admin role). By hand, on a Mac signed into Xcode with the
team's account:

```sh
cd crates/jatayu-app
cargo tauri ios build --target aarch64 --export-method app-store-connect
xcrun altool --upload-app -f gen/apple/build/arm64/Jatayu.ipa -t ios \
  --apiKey <key id> --apiIssuer <issuer id>
```

Every alpha and beta of 1.0.0 is version 1.0.0 to App Store Connect, so each upload
needs a build number it has not seen. The workflow asks for one
(`scripts/ios-next-build.mjs`); by hand, set `bundle.iOS.bundleVersion` to
what that script prints (it reads the same `APPLE_API_*` variables) and
commit it. To try a build on a
phone first, `--export-method debugging`, then `xcrun devicectl device
install app --device <udid> gen/apple/build/arm64/Jatayu.ipa` (the phone
registered with the team, and in Developer Mode).

**App usage on an iPhone is the exception, not the rule.** Apple gives the
data-access entitlement's grant to App Store and TestFlight installs only on
iPhones in the EU signed into an EU Apple Account; development builds work
in every region "by using an Apple-provided provisioning profile" (whether
an ordinary development profile counts is not confirmed). The simulator is
no help with any of Screen Time: authorisation never completes there, the
picker lists no apps, and the extensions never run. HealthKit works in the
simulator; Screen Time needs a real iPhone.

### Testing it on the emulator

Pair with `scripts/phone-test-vault.sh`'s vault as above, then:

```sh
PKG=app.jatayu.Jatayu
APK=gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
adb install -r $APK

# What the settings pages would grant, without tapping through them:
adb shell appops set $PKG GET_USAGE_STATS allow       # usage access
adb shell appops set $PKG SYSTEM_ALERT_WINDOW allow   # display over other apps
adb shell pm grant $PKG android.permission.POST_NOTIFICATIONS

# A file install's restriction, to see it and lift it:
adb push $APK /data/local/tmp/jatayu.apk
adb shell pm install -r --package-source 4 /data/local/tmp/jatayu.apk
adb shell appops set $PKG ACCESS_RESTRICTED_SETTINGS allow   # "Allow restricted settings"
```

**Usage.** Turn on Screen time → settings → This phone → app usage, then use
some apps and come back:

```sh
adb shell monkey -p com.android.chrome -c android.intent.category.LAUNCHER 1
adb shell am start -W -n com.android.settings/.Settings
adb shell input keyevent KEYCODE_HOME
adb shell dumpsys usagestats | grep -E 'MOVE_TO_FOREGROUND|ACTIVITY_RESUMED' | tail
```

"Sync now" on the settings page (or leaving the app and coming back) sends
them; the test vault's Screen time then lists the emulator as a device with
Chrome and Settings in it, and a second sync adds no time for what was
already sent.

**The guard.** In the test vault's Screen time, add a limit with
`com.android.chrome` under Apps and no minutes a day (blocked); on the
phone turn the guard on, then open Chrome (`adb shell monkey -p
com.android.chrome -c android.intent.category.LAUNCHER 1`): within a second
the guard's screen covers it, and Close goes home. `adb shell dumpsys
activity services $PKG` shows the service running, `adb shell dumpsys
notification | grep -i 'focus guard'` its notification; after `adb reboot`,
or after swiping Jatayu out of Recents, both are back without the app being
opened, and Chrome is still covered. The guard never covers Settings, the
dialer and call screens, the emergency screens, the launchers, the
keyboard, System UI, the permission controllers and installers, or Jatayu
itself, whatever a limit says (`UsageReader.neverCovered`), so a limit on
one of those does nothing on the phone.

**Health Connect.** The Android 14 and later images have it built in. The
debug build can write a day of sample records itself (yesterday: hourly
steps, heart rate every five minutes, the night's sleep with stages, a
weight and a run); release builds have no such receiver. Seeding the same
day again replaces those records rather than adding copies, which is also
how to see a changed record taken back and sent again:

```sh
for p in WRITE_STEPS WRITE_HEART_RATE WRITE_SLEEP WRITE_WEIGHT WRITE_EXERCISE; do
  adb shell pm grant $PKG android.permission.health.$p
done
adb shell am broadcast -n $PKG/app.jatayu.phone.DebugSeedReceiver   # result data: inserted=N
```

(Google's Health Connect Toolbox works too: `adb install` its APK.) Then
Health → Sources → Connect Health Connect on the phone, allow what it asks,
and sync: a "Health Connect" source of the phone's own appears in the test
vault's Health with the readings. `adb logcat -s Jatayu` says "health
seed: N records written" for the seed.

`adb logcat -s Jatayu` shows the sync's own lines (they begin `phone:`),
among them each feature's failure as the settings page then words it.

## Testing a phone vault

Start the emulator or simulator as in the sections above. Then, on the
phone:

- **Create the vault.** Setup → "Keep everything on this phone" → "On this
  phone". It asks for a password, because it opens a backup on a new phone.
- **Connect OpenRouter.** Setup's AI step → "Connect OpenRouter", which opens
  the browser for the sign-in and comes back by the redirect catcher.
- **Run the background work now.** Background passes are scheduled by the
  system, so force one. On Android, run the job directly:

  ```sh
  adb shell cmd jobscheduler run -f app.jatayu.Jatayu <job-id>
  ```

  The job's id is in `adb shell dumpsys jobscheduler`. Or ask WorkManager
  for its state:

  ```sh
  adb shell am broadcast -a "androidx.work.diagnostics.REQUEST_DIAGNOSTICS" -p app.jatayu.Jatayu
  ```

  On the iOS simulator, pause the app in Xcode and run this in the debugger
  console. It launches the refresh task as the system would:

  ```text
  e -l objc -- (void)[[BGTaskScheduler sharedScheduler] _simulateLaunchForTaskWithIdentifier:@"app.jatayu.Jatayu.refresh"]
  ```

The overnight pass (`app.jatayu.Jatayu.overnight` on iOS, and the job that
needs charging on Android) is forced the same way, with its own identifier.
