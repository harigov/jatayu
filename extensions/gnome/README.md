# Jatayu Screen time for GNOME Shell

GNOME on Wayland tells no ordinary program which window has focus, so the
Jatayu app cannot watch it from outside the way it does on Windows, macOS,
X11, wlroots or KDE. Code inside gnome-shell can see it, so on GNOME this
small extension is the collector: it watches the focused window, the idle
time and the lock screen, and posts runs of "this application, from then to
then" to the app every thirty seconds. See `docs/plans/screentime.md`.

It does three more things GNOME on Wayland keeps from programs. It tells Jatayu
where its own windows are, and puts them back there when the app starts (see
"Windows" below). It shows what you dictate in the field you are dictating
into, as you say it (see "Typing" below). And it lets you go to a window by
name (see "Places" below).

## Installing

From the app: **Settings → Screen time → Install the GNOME extension**. The
app copies `screentime@jatayu.app/` (compiled into its binary) to
`~/.local/share/gnome-shell/extensions/`, mints a heartbeats-only token, writes
`~/.config/jatayu/screentime-gnome.json` (mode 0600) and enables the
extension. On Wayland GNOME Shell only discovers a new extension at login, so
the first install needs one log out and back in; Settings says so.

By hand, for development:

```sh
cp -r extensions/gnome/screentime@jatayu.app ~/.local/share/gnome-shell/extensions/
gnome-extensions enable screentime@jatayu.app   # after the next login
```

The config is the app's to write -- installing from Settings once is the easy
way to get a token -- and looks like this:

```json
{
  "endpoint": "http://127.0.0.1:7399",
  "token": "…",
  "device": "laptop",
  "fingerprint": ""
}
```

`fingerprint` is the lower-case hex SHA-256 of the server certificate, only
for a sharing server's `https` address; empty uses ordinary TLS, or plain HTTP
to the app on loopback.

## What it does, and does not

- Counts only while a window has focus, input came within the vault's idle
  minutes (`GET /v1/screentime/hello`, default 3) and the screen is unlocked.
- Sends the application id (the desktop file id, else the window class), its
  name and the window title. The app drops titles if Settings says not to keep
  them.
- Never blocks the shell: async file reads, libsoup's async API, and a queue
  of at most 2000 heartbeats in memory while the app is unreachable.
- Draws nothing. It stays enabled on the lock screen (`unlock-dialog`) only so
  that a lock does not throw away the queue; while locked it counts nothing.

## Windows

The extension serves `app.jatayu.Windows` at `/app/jatayu/Windows` on the
Shell's bus name, `org.gnome.Shell`:

- `Look() -> s`: the monitors, and the title and frame of each of the caller's
  windows, as JSON.
- `Place(s title, i x, i y, b maximized)`: puts the caller's window of that
  title there, now or when it appears within fifteen seconds.

"The caller's" is by process id, as the bus reports it: no program learns of, or
moves, a window that is not its own. The app's half is
`crates/jatayu-app/src/windows/keep/linux/gnome.rs`.

## Typing

The extension serves `app.jatayu.Typing` at `/app/jatayu/Typing` for voice
typing (`docs/plans/voice-typing.md`):

- `Compose(s token, s text) -> b`: shows `text` in the field that has the
  keyboard the way an input method shows a word half typed: underlined, not yet
  part of the text, and replaced by the next `Compose`.
- `Commit(s token, s text) -> b`: puts `text` in the field in its place.
- `Cancel(s token)`: takes it away. So does the caller leaving the bus.

Both answer false when they cannot: no field has the keyboard, or it is one
that takes no input method (an X11 application's, mostly); it is a password or says it is private; the
screen is locked; or the text has a line break or another control character in
it, or is too long for Wayland. The app then types the words as it did before,
all at the end.

Writing in another program's window is what GNOME keeps from programs, so the
caller must send the token from `screentime-gnome.json`, which only this user's
own programs can read. The app's half is
`crates/jatayu-app/src/voicetyping/live/linux.rs`.

## Places

The extension serves `app.jatayu.Places` at `/app/jatayu/Places` for going
places by voice (`docs/plans/going-places.md`):

- `Windows(s token) -> a(susssbbb(iiii))`: every window the window switcher
  would offer, on every workspace, the one used last first: its id, process,
  application id and name, title, whether it is minimised, an X11 program's
  and the one in front, and its frame.
- `Raise(s token, s id) -> b`: brings that window forward, switching workspace
  and restoring it if need be. False if it has closed.
- `Field(s token) -> s (iiii) b`: where the keyboard is (`none`, `text`,
  `secret` or `unknown`), the text cursor, and whether that is known. It is
  `unknown` with no window in front, and in an X11 program's, which never
  tells the Shell of its fields.

What is open is nobody else's business, so the caller must send the same token
as for typing, and nothing is answered while the screen is locked. The app's
half is `crates/jatayu-focus/src/senses/linux/gnome.rs`.

## After an update

An update of the app writes the new extension over an installed one as it
starts; the Shell loads it only at the next login, so log out and in once. Until
then what the update added here does not answer.

Logs go to the shell's journal: `journalctl --user -b /usr/bin/gnome-shell | grep "Jatayu"`.
