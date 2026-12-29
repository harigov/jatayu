# Each app as an application of its own

Status: built, 28 Dec 2026, for 1.0.0-beta.6. Planned the same day, after two
rounds of review by Fable and Gemini Neon. Where this note and the code
disagree, the code wins: see *What was built differently* at the end.

Asked for: on a computer, start each app (Tasks, Mail, Notes…) from its own
icon and switch to it as an application of its own, while all of them use one
vault and one set of settings.

## The decision

**One process, many identities.** Jatayu stays one process that holds the
vault, the workers, the tray and the keys. With its main window hidden it is
the background service. An app window is what it is today
(`crates/jatayu-app/src/windows.rs`): a webview of that process. What is new is
that such a window can tell the desktop it is another application, and that an
icon can start straight into it.

Not a process for each app: only one may write a vault (`lockfile.rs`), so the
others would be clients over a local connection into an unlocked vault, which
does not exist and would need guarding, and about 155 shell commands would have
to be forwarded or repeated. On Linux and Windows it would look the same.
macOS is the one place it buys something, since a Dock icon belongs to a
process there, and nothing below has to be undone to add it later.

| | Icon to start it | Its own place in the dock and switcher | How it is known |
|---|---|---|---|
| Linux, GNOME | yes | yes | tried with a stand-in program: one GTK3 process, three applications in the dock, the overview and Alt+Tab, on Wayland and X11 |
| Linux, KDE and others | yes | expected | the same window id; not tried |
| Windows | yes | yes, a taskbar button each | Microsoft documents it for "a suite application"; LibreOffice and Chrome do it; not tried |
| macOS | no, Jatayu's Dock menu lists the apps | no | documentation only |

## What the person sees

- **An app is added by choice.** The app bar's right click and the app window's
  own menu offer "Add Tasks to your applications". The list of what is added is
  in Settings → General → **This computer**, not under Apps above it, which
  belongs to the vault and follows the person. Installing gives one icon.
- **The icon is called "Jatayu Tasks"**, and so is its window, which is "Tasks ·
  Jatayu" today. The owner's choice: GNOME cuts the longer names ("Jatayu
  Scr…"), and each app's own icon is what tells them apart. So the icons have
  to be easy to tell apart at a glance. `GenericName` and `Keywords` carry the
  app's own name, so typing "tasks" finds it.
- **It opens that app and nothing else**, whether or not Jatayu was running.
  Started cold, Jatayu itself stays in the tray.
- **Only an added app has its own identity.** Any other app window stays a
  window of Jatayu. (An id the desktop has no entry for gets a blank icon.)
- Home has no icon: Home is Jatayu. The Assistant has none at first: its mark
  is Jatayu's own.
- **Closing an app closes that app.** Closing Jatayu's main window never closes
  the others. Quit, in the tray, closes everything. The first time an app is
  closed and Jatayu goes on, it says so once, and where Quit is.
- **One lock.** Locking the screen locks every window of Jatayu here, and one
  password opens them all.
- **A link** goes to the app's own window if that is open, and to the main
  window otherwise. A link never opens a new window.
- The desktop's own settings can put a key on `jatayu-app --app todo`.

## What must be true first

An icon is a door into the vault from outside. Today an app window is only ever
opened from a main window somebody has unlocked.

1. **An icon must not open past the screen lock.** The idle lock and Ctrl+L
   hide a page; the vault stays open (`lockScreen` in `state.svelte.ts`). A new
   window finds the vault unlocked and shows its app (`start()`). Even now each
   page locks alone, so Ctrl+L in the main window leaves Tasks to be read. The
   lock becomes the shell's, one for this computer:
   - every page asks for it as it starts, so a window opened under it, by an
     icon or by anything in Rust, opens on the lock screen and shows its app
     after the password. Windows kept from last time wait until it is lifted;
   - Ctrl+L, the idle timer and the Lock button all set it. The shell lifts it
     when the password or the recovery code has been accepted there, by
     `verify_password` or by `unlock`, never on a page's word;
   - it is written down (`machine_config`) with the vault it is for, or
     quitting and pressing an icon would get past it wherever the keychain
     opens the vault. A vault with no password has no lock to write.

   It hides Jatayu's windows and no more. Commands are not refused under it,
   and the assistant, a phone, the mail cards and the tray's next meeting go on
   as they do now.
2. **One opening of the vault.** `bootstrap_local` checks, opens and sets with
   nothing held across the three. Two pages starting together can both open it;
   the second gets it read-only, and set last, it leaves everything read-only
   until a restart. The phone met this and has a lock for it
   (`phone::local::OPENING`); on a computer `shell::opening()` is empty. Make
   it real: `create_vault` and `open_at` already take it, `bootstrap_local`
   takes it round its own opening and `attach` round its own, each once, since
   it cannot be taken twice. Whoever waited looks again at what is open.
3. **Setup only in the main window.** `create_vault` closes every app window,
   the caller included, before the page has shown the recovery code. With no
   vault, with setup unfinished, or to open or connect to another vault, an app
   window hands over to the main one; the shell refuses those commands from an
   app window whatever the page does.
4. **A vault on another computer.** A computer starts on its own vault; only a
   phone goes back to the last remote one. So an icon would show the wrong
   tasks. The shell notes which vault was last looked at. If it was another
   computer's and Jatayu is not running, an icon opens the main window, where
   it is connected to as now. Once connected, icons work. Reconnecting by
   itself is work of its own: `attach` closes every app window, and it would
   send the device key with nobody at the screen.
5. **A main page that works.** It is hidden more than before, and the tray, the
   badge and notifications are routed from it. It tells the shell when it is
   ready; if it has not within a few seconds of a hidden start, the main window
   is shown, app window or not.

## How it works

**Starting (`launch.rs`, new).** One parser for the program's arguments:
`--app <section>`, checked against `APPS`, beside `--hidden`. An address or an
item is never taken from there.

- *Running:* the single-instance callback opens or raises that window and not
  the main one. It only hands over to a task: on Windows it runs inside a
  synchronous window message, where building a window deadlocks.
- *Not running:* a hidden start, by the same test everywhere `--hidden` is
  asked about now (`login.rs`, `windows/keep.rs`), and the app's window beside
  it. The other windows of last time wait for the main one to be opened.
  `windows::open` leaves a window that is already open alone when it was not
  asked for focus; today it takes the keyboard.

**Coming to the front.** Wayland and X11 let a window come forward only with
the token the launcher gave. The plugin passes on arguments and not the
environment, so the token is lost, and an open window stayed behind the program
in front. The second process runs itself again with the token among its
arguments. Raising also has to go to GTK: tao's `set_focus` does nothing for a
window its own `show` has not reached yet, so raising a hidden one is shown and
not brought forward. One function does it, as `writing/linux/wayland.rs` does,
for the main window, app windows and a notification's click.

**Identity (`windows/identity/`, a file a system).** The id is
`app.jatayu.Jatayu.<section>`: the section, since labels change. App windows are
built hidden, given it, and shown.

- *Wayland:* `gdk_wayland_window_set_application_id` each time the window is
  mapped. Before that it is silently ignored, and a window hidden and shown
  again goes back to being Jatayu.
- *X11:* WM_CLASS after the window is made and before it is shown. No change to
  tao is needed.
- *Windows:* `System.AppUserModel.ID` and both icon sizes on the window,
  cleared before it goes, and an id for the process. The shortcut has the same
  id, so Microsoft says to leave the relaunch properties off.
- *The process keeps one identity* for portals, notifications and the badge,
  whichever icon started it: the three readers of `GIO_LAUNCHED_DESKTOP_FILE`
  ignore our own app ids and use the first of Jatayu's own desktop files that
  is installed (the `.deb` and a build from the checkout name it differently).
  The portals also need `app.jatayu.Jatayu.desktop` to exist, which the `.deb`
  lacks; it is written, hidden, with the first icon. Somebody who had given
  permission for a shortcut may be asked once more.
- *Screen time* folds `app.jatayu.Jatayu.*` back into Jatayu, or GNOME would
  count each added app as a program nobody has filed.

**The icons on disk (`jatayu-os`, beside `login`).** Add, remove, list, repair.
Linux: a desktop file and an SVG in the person's own data folder, with
`TryExec`, so that they vanish by themselves when Jatayu is removed. Windows: a
shortcut in the person's Start menu, and an `.ico`; both installers (MSI and
NSIS) remove them. No administrator. What was added is kept in
`machine_config`, and starting Jatayu repairs a program that has moved, as
`login::refresh` does. An icon for an app switched off since opens its window,
which hands over to the main one saying the app is off, once the vault is open.

**Staying and going.**

- Closing the main window hides it while the tray is up or an app window is
  open.
- With no tray, closing the last app window while the main one is hidden quits,
  by the tray's own Quit, so everything is saved and locked. Asked first: work
  that needs no window (`stays_resident`) keeps Jatayu going, with the hotkey,
  as now.
- `login::settle` leaves the main window hidden while an app window is open.

**"Is the person at Jatayu?"** `presence` and `remote` count any of its windows.
Meeting offers and mail cards go on asking about the main window alone: what
they want to know is whether the banner it would draw can be seen. Counting
Tasks there would lose a meeting offer without a word.

## In what order

0. **Two faults of today's app windows**, fixed on their own: a question asked
   there is sent and no answer is shown (draw the chat panel in them), and a
   link to another app loses what it was to (a task's email opens Mail, not the
   message).
1. **Linux, one release:** all of the above. This is the first thing to see.
   Before the rest of it: measure the memory of one, two and five app windows,
   and prove with Jatayu itself that a cold start gives the keyboard to the app
   and not the hidden window.
2. **Between windows:** an update that brings the main window back only if it
   was showing (the installers take no arguments of ours, so that is written
   down); links and notifications to an app's open window (the app is read from
   the address in Rust, `jatayu_core::notice`; one that names no app goes to
   the main window); and a call that rings in one window.
3. **Windows.**
4. **macOS:** the Dock menu, and a click on the Dock icon that raises the app
   window in use and not always the main one. Settings says that icons of their
   own are for Linux and Windows.

Icons are drawn by a script from `symbols.ts` and the hues in `theme.css` on
the main icon's tile, and checked in. With the names cut short, the icon is
what a person goes by: all of them are looked at side by side at 32 pixels
before they ship, and Tasks, Files, Practice and Money, four near greens, are
given colours or shapes that cannot be confused.

## What it does not give

Said in the help page, since people will expect it of an application:

- Closing Tasks does not lock the vault or stop Jatayu.
- A crash of Jatayu takes every app with it.
- The desktop's settings for notifications and sound, and its list of windows
  to share, know one Jatayu.

## Left out, for now

- **Small macOS bundles that only ask Jatayu to open a window.** The icon would
  bounce, vanish and never show as running. Both reviewers called that broken.
  A real one needs a process for each app.
- A count on each app's own icon: only Tasks, Mail and the Assistant have one,
  and Windows cannot badge a closed app.
- Screen time told apart by app: Windows and macOS see one program, so all of
  it stays Jatayu's.
- Hiding the mail cards and the tray's next meeting under the screen lock. They
  are not hidden today. Neon would; it is a question of its own.
- A start that arrives while Jatayu is quitting. The icon is pressed again.
- Opening a new window for a link; pinning to the dock for the person;
  `mailto:` links; single apps from the browser. Anything on a phone.

## How it is tested

- Unit tests for the rules: arguments, what closing means, what an icon file
  says, where a link goes.
- A window started under a screen lock shows the lock, by every way in; and
  after quitting and starting again. Two starts at once leave a vault that can
  be written.
- GNOME in the private headless shell, Wayland and X11, with Jatayu itself:
  cold, warm, behind another program, twice quickly, locked, no vault, after an
  update, with no tray; a meeting offer while only Tasks is open; and the
  portal's question after the first icon is added, on a cold start.
- KDE, after the first release.
- Signing out of the computer with typing unsaved in two windows.
- Windows and macOS need a real computer each; CI only compiles them.

## What the reviews changed

Fable and Gemini Neon read the draft against the code, apart, and then the
revision. Of the revision Fable said ready after three changes, Neon not until
three were made; they are in, but for what is under *Not taken*, and neither
has read it since. Both cut badges, screen time
told apart, the macOS bundles and new windows for links.

- **From Fable:** the lock is written down, set by the Lock button too and
  lifted by either way in; the main page says when it is ready; `TryExec`;
  reconnecting to another computer taken out; the opening lock taken once.
- **From Neon:** raising a hidden window through GTK; one lock over every way a
  vault is opened; the list under This computer; what would have lost a meeting
  offer; a cold start from an icon counting as a hidden one.
- **Decided by the owner:** Jatayu first in the name. Neon would have put the
  app first.
- **Not taken:** refusing every command under the screen lock (Neon, since
  withdrawn but for the mail cards and the tray, see *Left out*). Titles
  clashing when GNOME places windows (Neon, withdrawn). Relaunch properties on Windows (Fable, withdrawn). One window ringing for a
  call before the first release (Neon): it rings in each today, and step 2 is
  next. A portal dialog hung on an app's window: the surface has to outlive the
  question, and only the main window does.

## What was built differently

- **Adding an icon** is on the app's right-click menu in the app bar, and in the
  command bar, which a window of one app has too. An app window has no menu of
  its own for it. Settings → General → This computer keeps the list, with **Add
  an app** and **Remove**.
- **A link followed in the main window stays in the main window.** What goes to
  an app's own window is a notification's click, a card on the panel, the
  assistant showing an app, and a link followed from another app's window.
- **App windows have Ask and the assistant's rail**, which they did not. This is
  the first of the two faults in step 0; the second is `handover.ts`.
- **The three readers of `GIO_LAUNCHED_DESKTOP_FILE`** take the launching file
  unless it is an app's own. Only notifications then look for an installed one
  of Jatayu's; the badge and the portals keep their own lists.
- **A call rings in the window with the keyboard**, else in one that shows, the
  main one first, else in one that is minimised.
- **The Lock button waits.** It drops the key, so it lets every other window
  finish writing first, for three seconds at most (`windowlock::window_hidden`).
- **A vault with no password** has no lock over the windows, so there Ctrl+L
  hides only the window it was pressed in, as it always did.

