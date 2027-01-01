// What the Jatayu app needs of GNOME Shell and cannot do from outside it: to
// know which application had your attention, reported to the app as
// heartbeats, to put the app's own windows back where they were, to show what
// you dictate in the field you are dictating it into as you say it, and to go
// to the window you name.
//
// GNOME on Wayland tells no ordinary program which window has focus, so the
// app cannot watch it from outside; code running inside gnome-shell can. Nor
// does it tell a program where its windows are, or let it move them: the
// second half, `Windows` below, answers that over D-Bus, to each program about
// its own windows alone. Nor does it let a program write in another's text
// field, as an input method does: `Typing`, after it, does so for the app's
// voice typing. Nor does it tell a program what else is open, bring another's
// window forward, or say whether a field has the keyboard: `Places`, after
// that, does so for going somewhere by voice. Those two answer a caller who
// knows the token below and no other.
//
// The first half watches the focused window, the idle
// time and the lock screen, joins what it sees into runs, and posts the runs
// every thirty seconds. What it watches, when and why is decided here, by the
// same rule every collector applies -- focused, not idle, not locked -- so the
// app never has to guess. See `docs/plans/screentime.md` in the app's tree.
//
// It never blocks: the shell's main loop is the whole desktop's, and a
// synchronous request here would freeze every window. The config file is
// read asynchronously, the network is libsoup's async API, and a delivery that
// fails stays in a small queue in memory (capped, oldest dropped first) for
// the next one.
//
// The config is written by the app when it installs this extension:
// `$XDG_CONFIG_HOME/jatayu/screentime-gnome.json`, holding the endpoint,
// a heartbeats-only token, this machine's name, and -- only for a sharing
// server's https address -- the SHA-256 fingerprint of its certificate. It is
// read again every minute, so installing later, or a fresh token, works
// without reloading the shell.
//
// `session-modes` includes `unlock-dialog` so that locking the screen does
// not disable the extension and throw away the queue and the run in progress
// at every lock. Nothing is drawn, here or on the lock screen; while locked
// it only stops counting.

import Clutter from "gi://Clutter";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import IBus from "gi://IBus";
import Meta from "gi://Meta";
import Soup from "gi://Soup?version=3.0";
import Shell from "gi://Shell";

import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

// How often the focused window is looked at, besides every focus change.
const TICK_SECONDS = 5;
// How often runs are sent.
const FLUSH_SECONDS = 30;
// How often the config file is read again.
const CONFIG_SECONDS = 60;
// How often the vault's idle setting is asked for again.
const HELLO_SECONDS = 600;
// Two samples further apart than this are not one run: the machine slept,
// the shell stalled, or the clock moved. A gap is never counted.
const MAX_GAP_MS = 30 * 1000;
// The most heartbeats kept while the app cannot be reached.
const MAX_QUEUE = 2000;
const DEFAULT_IDLE_MINUTES = 3;
const COLLECTOR = "gnome";

// Where windows are, for the program whose windows they are. Its other half is
// `crates/jatayu-app/src/windows/keep/linux/gnome.rs`.
const WINDOWS_PATH = "/app/jatayu/Windows";
const WINDOWS_INTERFACE = `
<node>
  <interface name="app.jatayu.Windows">
    <method name="Look">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="Place">
      <arg type="s" direction="in" name="title"/>
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="b" direction="in" name="maximized"/>
    </method>
  </interface>
</node>`;
// How long a window asked for before it appeared is waited for.
const PLACE_WITHIN_MS = 15 * 1000;

// Writing what is dictated in the field that has the keyboard. Its other half
// is `crates/jatayu-app/src/voicetyping/live/linux.rs`.
const TYPING_PATH = "/app/jatayu/Typing";
const TYPING_INTERFACE = `
<node>
  <interface name="app.jatayu.Typing">
    <method name="Compose">
      <arg type="s" direction="in" name="token"/>
      <arg type="s" direction="in" name="text"/>
      <arg type="b" direction="out" name="shown"/>
    </method>
    <method name="Commit">
      <arg type="s" direction="in" name="token"/>
      <arg type="s" direction="in" name="text"/>
      <arg type="b" direction="out" name="typed"/>
    </method>
    <method name="Cancel">
      <arg type="s" direction="in" name="token"/>
    </method>
  </interface>
</node>`;
// Wayland gives a field at most 4000 bytes at a time.
const MOST_BYTES = 3900;

// What is open, and where the keyboard is. Its other half is
// `crates/jatayu-focus/src/senses/linux/gnome.rs`.
const PLACES_PATH = "/app/jatayu/Places";
// A window is its id, process, application id and name, title, whether it is
// minimised, an X11 program's and the one in front, and its frame.
const PLACES_INTERFACE = `
<node>
  <interface name="app.jatayu.Places">
    <method name="Windows">
      <arg type="s" direction="in" name="token"/>
      <arg type="a(susssbbb(iiii))" direction="out" name="windows"/>
    </method>
    <method name="Raise">
      <arg type="s" direction="in" name="token"/>
      <arg type="s" direction="in" name="id"/>
      <arg type="b" direction="out" name="found"/>
    </method>
    <method name="Field">
      <arg type="s" direction="in" name="token"/>
      <arg type="s" direction="out" name="field"/>
      <arg type="(iiii)" direction="out" name="cursor"/>
      <arg type="b" direction="out" name="known"/>
    </method>
  </interface>
</node>`;

export default class ScreenTimeExtension extends Extension {
  enable() {
    this._windows = new Windows();
    this._typing = new Typing(() => this._config?.token);
    this._places = new Places(() => this._config?.token);

    // The config as last read (null until there is one), and its text, so
    // an unchanged file is not reparsed.
    this._config = null;
    this._configText = null;
    this._toldMissing = false;
    this._toldFailing = false;
    // From GET /v1/screentime/hello.
    this._idleMinutes = DEFAULT_IDLE_MINUTES;
    this._helloDevice = "";
    // The run in progress, finished runs not yet queued, the queue of
    // heartbeats waiting to be sent, and when the last sample was taken.
    this._open = null;
    this._done = [];
    this._queue = [];
    this._last = 0;
    this._sending = false;
    this._asking = false;

    this._cancellable = new Gio.Cancellable();
    this._session = new Soup.Session({ timeout: 20 });
    this._tracker = Shell.WindowTracker.get_default();

    this._focusId = global.display.connect("notify::focus-window", () =>
      this._sample(),
    );
    this._tickId = GLib.timeout_add_seconds(
      GLib.PRIORITY_DEFAULT,
      TICK_SECONDS,
      () => {
        this._sample();
        return GLib.SOURCE_CONTINUE;
      },
    );
    this._flushId = GLib.timeout_add_seconds(
      GLib.PRIORITY_DEFAULT,
      FLUSH_SECONDS,
      () => {
        this._flush();
        return GLib.SOURCE_CONTINUE;
      },
    );
    this._configId = GLib.timeout_add_seconds(
      GLib.PRIORITY_DEFAULT,
      CONFIG_SECONDS,
      () => {
        this._readConfig();
        return GLib.SOURCE_CONTINUE;
      },
    );
    this._helloId = GLib.timeout_add_seconds(
      GLib.PRIORITY_DEFAULT,
      HELLO_SECONDS,
      () => {
        this._hello();
        return GLib.SOURCE_CONTINUE;
      },
    );

    this._readConfig();
  }

  disable() {
    this._windows?.destroy();
    this._windows = null;
    this._typing?.destroy();
    this._typing = null;
    this._places?.destroy();
    this._places = null;
    if (this._focusId) global.display.disconnect(this._focusId);
    for (const id of [
      this._tickId,
      this._flushId,
      this._configId,
      this._helloId,
    ]) {
      if (id) GLib.Source.remove(id);
    }
    // Cancelled first, so a callback already queued sees it and returns
    // without touching anything below.
    this._cancellable?.cancel();
    this._session?.abort();

    this._focusId = null;
    this._tickId = null;
    this._flushId = null;
    this._configId = null;
    this._helloId = null;
    this._cancellable = null;
    this._session = null;
    this._tracker = null;
    this._config = null;
    this._configText = null;
    this._open = null;
    this._done = null;
    this._queue = null;
  }

  // --- The config file -------------------------------------------------

  _readConfig() {
    const path = GLib.build_filenamev([
      GLib.get_user_config_dir(),
      "jatayu",
      "screentime-gnome.json",
    ]);
    const cancellable = this._cancellable;
    Gio.File.new_for_path(path).load_contents_async(
      cancellable,
      (file, result) => {
        if (cancellable.is_cancelled()) return;
        let text;
        try {
          const [, contents] = file.load_contents_finish(result);
          text = new TextDecoder().decode(contents);
        } catch (e) {
          if (!this._toldMissing) {
            console.log(
              `Jatayu Screen time: waiting for the app to set this up (${path}: ${e.message})`,
            );
            this._toldMissing = true;
          }
          this._config = null;
          this._configText = null;
          return;
        }
        this._toldMissing = false;
        if (text === this._configText) return;
        const config = parseConfig(text);
        if (!config) {
          console.warn(
            `Jatayu Screen time: ${path} is not a config this version understands`,
          );
          this._config = null;
          this._configText = null;
          return;
        }
        this._config = config;
        this._configText = text;
        this._hello();
      },
    );
  }

  // --- Watching ----------------------------------------------------------

  // Look at what is in front of the person now, and fold it into the runs.
  // Not configured means nobody to tell, so nothing is watched at all.
  _sample() {
    if (!this._config) return;
    join(this, Date.now(), this._observe());
  }

  // The focused application, or null when nothing counts: locked, idle past
  // the vault's setting, or no window has focus.
  _observe() {
    if (Main.screenShield?.locked || Main.sessionMode.isLocked) return null;
    const idleMs = global.backend.get_core_idle_monitor().get_idletime();
    if (idleMs >= this._idleMinutes * 60 * 1000) return null;
    const win = global.display.focus_window;
    if (!win) return null;
    const { app, name } = appOf(this._tracker, win);
    if (!app) return null;
    return { app, name, title: win.get_title() ?? "" };
  }

  // --- Sending -------------------------------------------------------------

  _flush() {
    for (const run of take(this)) {
      this._queue.push({
        kind: "app",
        app: run.app,
        name: run.name,
        title: run.title,
        start: new Date(run.start).toISOString(),
        end: new Date(run.end).toISOString(),
      });
    }
    trimQueue(this._queue);
    if (!this._config || this._sending || this._queue.length === 0) return;

    const beats = this._queue.splice(0, this._queue.length);
    const body = { collector: COLLECTOR, beats };
    // On the app's own listener `hello` names this machine as the app
    // currently calls it; a sharing server answers with no name, and
    // then the one written into the config is it.
    const device = this._helloDevice || this._config.device;
    if (device) body.device = device;
    const msg = this._message("POST", "/v1/screentime/heartbeats", body);
    if (!msg) {
      this._requeue(beats);
      return;
    }

    this._sending = true;
    const cancellable = this._cancellable;
    this._session.send_and_read_async(
      msg,
      GLib.PRIORITY_DEFAULT,
      cancellable,
      (session, result) => {
        if (cancellable.is_cancelled()) return;
        this._sending = false;
        let status = 0;
        try {
          session.send_and_read_finish(result);
          status = msg.get_status();
        } catch (e) {
          this._failing(e.message);
          this._requeue(beats);
          return;
        }
        if (status >= 200 && status < 300) {
          this._toldFailing = false;
          return;
        }
        if (status === 400 || status === 413) {
          // Sending the same body again would be refused again, and
          // would block everything queued behind it.
          console.warn(
            `Jatayu Screen time: the app refused ${beats.length} heartbeats (HTTP ${status})`,
          );
          return;
        }
        if (status === 401 || status === 403) {
          // Most likely a fresh token in the file, written by a
          // reinstall; read it now rather than in a minute.
          this._configText = null;
          this._readConfig();
        }
        this._failing(`HTTP ${status}`);
        this._requeue(beats);
      },
    );
  }

  // Ask the vault how long without input counts as idle, and this
  // machine's name.
  _hello() {
    if (!this._config || this._asking) return;
    const msg = this._message("GET", "/v1/screentime/hello", null);
    if (!msg) return;
    this._asking = true;
    const cancellable = this._cancellable;
    this._session.send_and_read_async(
      msg,
      GLib.PRIORITY_DEFAULT,
      cancellable,
      (session, result) => {
        if (cancellable.is_cancelled()) return;
        this._asking = false;
        try {
          const bytes = session.send_and_read_finish(result);
          if (msg.get_status() !== 200) return;
          const hello = JSON.parse(
            new TextDecoder().decode(bytes.get_data() ?? new Uint8Array()),
          );
          const minutes = Number(hello.idleMinutes);
          if (Number.isFinite(minutes) && minutes >= 1 && minutes <= 60)
            this._idleMinutes = minutes;
          this._helloDevice =
            typeof hello.device === "string" ? hello.device.trim() : "";
        } catch (e) {
          // Not reachable yet; the next hello, or the next config
          // change, asks again. The default idle time stands.
        }
      },
    );
  }

  _message(method, path, body) {
    let msg = null;
    try {
      msg = Soup.Message.new(method, this._config.endpoint + path);
    } catch (e) {
      msg = null;
    }
    if (!msg) {
      this._failing(`not an address: ${this._config.endpoint}`);
      return null;
    }
    msg.request_headers.append("Authorization", `Bearer ${this._config.token}`);
    if (body !== null) {
      const bytes = new TextEncoder().encode(JSON.stringify(body));
      msg.set_request_body_from_bytes(
        "application/json",
        new GLib.Bytes(bytes),
      );
    }
    const pin = this._config.fingerprint;
    if (pin) {
      // A sharing server's certificate is its own, signed by nobody,
      // so the usual check refuses it; it is taken only when it is
      // byte for byte the one the app was told about.
      msg.connect(
        "accept-certificate",
        (_msg, cert) => fingerprintOf(cert) === pin,
      );
    }
    return msg;
  }

  _requeue(beats) {
    if (!this._queue) return;
    this._queue.unshift(...beats);
    trimQueue(this._queue);
  }

  _failing(why) {
    if (this._toldFailing) return;
    console.log(
      `Jatayu Screen time: could not reach the app (${why}); keeping heartbeats for later`,
    );
    this._toldFailing = true;
  }
}

// --- The app's windows -----------------------------------------------------

// Serves `app.jatayu.Windows` on the Shell's own connection to the session
// bus. Any program may call it and is answered about its own windows: the ones
// whose process is the caller's, which the bus vouches for. So it tells nobody
// anything about anybody else's windows, and moves none of theirs.
class Windows {
  constructor() {
    this._cancellable = new Gio.Cancellable();
    // Windows not there yet: { pid, title, x, y, maximized, until }.
    this._waiting = [];
    // The actors of windows that are to be placed and are not drawn yet.
    this._drawing = new Set();
    this._object = Gio.DBusExportedObject.wrapJSObject(WINDOWS_INTERFACE, this);
    this._object.export(Gio.DBus.session, WINDOWS_PATH);
    this._createdId = global.display.connect("window-created", (_, win) =>
      this._created(win),
    );
  }

  destroy() {
    global.display.disconnect(this._createdId);
    this._cancellable.cancel();
    for (const actor of this._drawing) actor.disconnectObject(this);
    this._drawing.clear();
    this._object.unexport();
    this._waiting = [];
  }

  // The monitors, and where each of the caller's windows is, as JSON.
  LookAsync(_params, invocation) {
    this._caller(invocation, (pid) => {
      const screens = [];
      for (let i = 0; i < global.display.get_n_monitors(); i++) {
        screens.push({
          bounds: plain(global.display.get_monitor_geometry(i)),
          work: plain(Main.layoutManager.getWorkAreaForMonitor(i)),
        });
      }
      const windows = this._of(pid).map((win) => ({
        title: win.get_title() ?? "",
        frame: plain(win.get_frame_rect()),
      }));
      const primary = Math.max(0, global.display.get_primary_monitor());
      const json = JSON.stringify({ screens, primary, windows });
      return new GLib.Variant("(s)", [json]);
    });
  }

  // Put the caller's window called `title` at `x`, `y`: now, or as it appears.
  PlaceAsync([title, x, y, maximized], invocation) {
    this._caller(invocation, (pid) => {
      const asked = { title, x, y, maximized };
      const win = this._of(pid).find((w) => w.get_title() === title);
      if (win && isDrawn(win)) {
        put(win, asked);
        return null;
      }
      const now = Date.now();
      this._waiting = this._waiting.filter(
        (w) => w.until > now && !(w.pid === pid && w.title === title),
      );
      this._waiting.push({ ...asked, pid, until: now + PLACE_WITHIN_MS });
      if (win) this._watch(win);
      return null;
    });
  }

  // Answer `invocation` with what `work` makes of the caller's process id.
  _caller(invocation, work) {
    const cancellable = this._cancellable;
    Gio.DBus.session.call(
      "org.freedesktop.DBus",
      "/org/freedesktop/DBus",
      "org.freedesktop.DBus",
      "GetConnectionUnixProcessID",
      new GLib.Variant("(s)", [invocation.get_sender()]),
      new GLib.VariantType("(u)"),
      Gio.DBusCallFlags.NONE,
      -1,
      cancellable,
      (bus, result) => {
        try {
          const [pid] = bus.call_finish(result).deepUnpack();
          if (cancellable.is_cancelled()) return;
          invocation.return_value(work(pid));
        } catch (e) {
          invocation.return_dbus_error("app.jatayu.Windows.Failed", e.message);
        }
      },
    );
  }

  _of(pid) {
    return global
      .get_window_actors()
      .map((actor) => actor.meta_window)
      .filter(
        (win) =>
          win?.get_pid() === pid &&
          win.get_window_type() === Meta.WindowType.NORMAL,
      );
  }

  // A window appeared, with no title yet to know it by.
  _created(win) {
    const pid = win.get_pid();
    if (this._waiting.some((w) => w.pid === pid)) this._watch(win);
  }

  // Put `win` in its place, if one was asked for, once it has been drawn.
  // Until then it has no size, and the Shell chooses a place for it as it
  // gets one, over any it was given before. This is the same frame it is
  // first shown in.
  _watch(win) {
    const pid = win.get_pid();
    const actor = win.get_compositor_private();
    if (!actor || this._drawing.has(actor)) return;
    const gone = () => {
      actor.disconnectObject(this);
      this._drawing.delete(actor);
    };
    const drawn = () => {
      gone();
      const now = Date.now();
      const title = win.get_title();
      const at = this._waiting.findIndex(
        (w) => w.pid === pid && w.title === title,
      );
      if (at < 0) return;
      const [asked] = this._waiting.splice(at, 1);
      if (asked.until > now) put(win, asked);
    };
    this._drawing.add(actor);
    actor.connectObject("first-frame", drawn, "destroy", gone, this);
  }
}

// --- Dictation, in the field it is for --------------------------------------

// Serves `app.jatayu.Typing` beside `Windows`. What is being said is shown in
// the field that has the keyboard the way an input method shows a word half
// typed -- underlined, and not yet part of the text -- so it can go on
// changing, and is only then put in, or taken away.
//
// It writes in other programs' windows, which GNOME lets no program do unasked,
// so a caller must know the token in the app's config, which only this user's
// own programs can read. Nothing is written while the screen is locked, in a
// password field, or with a character in it that could press Enter.
class Typing {
  constructor(token) {
    this._token = token;
    // The caller whose words are showing, and the watch on it: they are taken
    // away if it goes.
    this._sender = null;
    this._watchId = 0;
    this._object = Gio.DBusExportedObject.wrapJSObject(TYPING_INTERFACE, this);
    this._object.export(Gio.DBus.session, TYPING_PATH);
  }

  destroy() {
    this._clear();
    this._object.unexport();
  }

  // Show `text` as what is being typed, in place of what was shown before.
  // False if there is no field to show it in.
  ComposeAsync([token, text], invocation) {
    this._answer(invocation, token, () => {
      if (!canType(text)) {
        this._clear();
        return new GLib.Variant("(b)", [false]);
      }
      this._watch(invocation.get_sender());
      show(text);
      return new GLib.Variant("(b)", [true]);
    });
  }

  // Put `text` in the field, in place of what was shown.
  CommitAsync([token, text], invocation) {
    this._answer(invocation, token, () => {
      this._clear();
      const can = canType(text);
      if (can) Main.inputMethod.commit(text);
      return new GLib.Variant("(b)", [can]);
    });
  }

  // Take away what was shown.
  CancelAsync([token], invocation) {
    this._answer(invocation, token, () => {
      this._clear();
      return null;
    });
  }

  _answer(invocation, token, work) {
    answer(invocation, "app.jatayu.Typing.Failed", token, this._token, work);
  }

  _watch(sender) {
    if (this._sender === sender) return;
    this._unwatch();
    this._sender = sender;
    this._watchId = Gio.bus_watch_name_on_connection(
      Gio.DBus.session,
      sender,
      Gio.BusNameWatcherFlags.NONE,
      null,
      () => this._clear(),
    );
  }

  _unwatch() {
    if (this._watchId) Gio.bus_unwatch_name(this._watchId);
    this._watchId = 0;
    this._sender = null;
  }

  _clear() {
    if (!this._sender) return;
    this._unwatch();
    show(null);
  }
}

// --- Going to a place by name ----------------------------------------------

// Serves `app.jatayu.Places` beside the other two: every window a person can go
// to, bringing one of them forward, and whether a field has the keyboard.
//
// It tells what is open and moves other programs' windows, which GNOME lets no
// program do unasked, so a caller must know the token, as for `Typing`. Nothing
// is answered while the screen is locked, and nothing here is ever typed.
class Places {
  constructor(token) {
    this._token = token;
    this._object = Gio.DBusExportedObject.wrapJSObject(PLACES_INTERFACE, this);
    this._object.export(Gio.DBus.session, PLACES_PATH);
  }

  destroy() {
    this._object.unexport();
  }

  // The windows, the one used last first.
  WindowsAsync([token], invocation) {
    this._answer(invocation, token, () => {
      const tracker = Shell.WindowTracker.get_default();
      const focus = global.display.focus_window;
      // A dialog attached to a window is that window, as the switcher has it.
      const front = focus?.is_attached_dialog()
        ? focus.get_transient_for()
        : focus;
      const windows = openWindows().map((win) => {
        const { app, name } = appOf(tracker, win);
        const { x, y, width, height } = plain(win.get_frame_rect());
        return [
          String(win.get_id()),
          Math.max(0, win.get_pid()),
          app,
          name,
          win.get_title() ?? "",
          win.minimized,
          isX11(win),
          win === front,
          [x, y, width, height],
        ];
      });
      return new GLib.Variant("(a(susssbbb(iiii)))", [windows]);
    });
  }

  // Bring the window `id` forward, on whichever workspace it is. False if it
  // has closed.
  RaiseAsync([token, id], invocation) {
    this._answer(invocation, token, () => {
      const win = openWindows().find((w) => String(w.get_id()) === id);
      if (win) {
        if (Main.overview.visible) Main.overview.hide();
        Main.activateWindow(win);
      }
      return new GLib.Variant("(b)", [!!win]);
    });
  }

  // Where the keyboard is: "none", "text", "secret" or "unknown", the text
  // cursor, and whether that is known.
  FieldAsync([token], invocation) {
    this._answer(invocation, token, () => {
      const win = global.display.focus_window;
      const input = Main.inputMethod;
      let field = "unknown";
      let cursor = null;
      // An X11 program never tells the Shell of its fields, so "none" would
      // be a guess.
      if (win && !isX11(win)) {
        if (!input?.currentFocus) {
          field = "none";
        } else if (isSecret(input)) {
          field = "secret";
        } else {
          field = "text";
          cursor = input._cursorRect ?? null;
        }
      }
      const at = [
        cursor?.x ?? 0,
        cursor?.y ?? 0,
        cursor?.width ?? 0,
        cursor?.height ?? 0,
      ].map(Math.round);
      // All zero is a field that has not said where its cursor is.
      const known = at.some((n) => n !== 0);
      return new GLib.Variant("(s(iiii)b)", [field, at, known]);
    });
  }

  _answer(invocation, token, work) {
    answer(invocation, "app.jatayu.Places.Failed", token, this._token, () => {
      if (Main.screenShield?.locked || Main.sessionMode.isLocked)
        throw new Error("the screen is locked");
      return work();
    });
  }
}

// The windows the window switcher would offer, on every workspace, the one used
// last first.
function openWindows() {
  return global.display
    .get_tab_list(Meta.TabList.NORMAL_ALL, null)
    .map((w) => (w.is_attached_dialog() ? w.get_transient_for() : w))
    .filter((w, i, all) => !w.skip_taskbar && all.indexOf(w) === i);
}

function isX11(win) {
  return win.get_client_type() === Meta.WindowClientType.X11;
}

// --- What both of those use ------------------------------------------------

// Answer `invocation` with what `work` makes, for a caller whose `given` token
// is the one `token()` returns, and for no other.
function answer(invocation, failed, given, token, work) {
  if (!given || given !== token()) {
    invocation.return_dbus_error(failed, "not the Jatayu app");
    return;
  }
  try {
    invocation.return_value(work());
  } catch (e) {
    invocation.return_dbus_error(failed, e.message);
  }
}

// The application `win` belongs to: its id, "" when there is nothing to call it
// by, and its name, which may be "" too.
function appOf(tracker, win) {
  const app = tracker.get_window_app(win);
  let id = app?.get_id() ?? "";
  if (id.endsWith(".desktop")) id = id.slice(0, -".desktop".length);
  // A window with no desktop file is a `window:<n>` app to the tracker, which
  // names nothing that lasts past the window.
  if (!id || id.startsWith("window:"))
    id = win.get_wm_class() || win.get_wm_class_instance() || "";
  return { app: id, name: app?.get_name() ?? "" };
}

// Whether the field that has the keyboard is for something secret.
function isSecret(input) {
  // Kept by the Shell as IBus says them, not as Clutter does.
  const { PASSWORD, PIN } = IBus.InputPurpose;
  if (input._purpose === PASSWORD || input._purpose === PIN) return true;
  const { HIDDEN_TEXT, PRIVATE } = IBus.InputHints;
  return !!(input._hints & (HIDDEN_TEXT | PRIVATE));
}

// Whether a field that takes text has the keyboard, and `text` may go in it.
function canType(text) {
  const input = Main.inputMethod;
  if (!input?.currentFocus || Main.sessionMode.isLocked) return false;
  if (isSecret(input)) return false;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/.test(text)) return false;
  return new TextEncoder().encode(text).length <= MOST_BYTES;
}

// Show `text` with the cursor after it, or nothing for null. Cleared, not put
// in, if the field loses the keyboard meanwhile.
function show(text) {
  const end = text ? [...text].length : 0;
  Main.inputMethod.set_preedit_text(
    text || null,
    end,
    end,
    Clutter.PreeditResetMode.CLEAR,
  );
}

// Move `win`, which keeps its size, to where `asked` says.
function put(win, asked) {
  // A maximised window is moved by unmaximising it first; GNOME 49 took the
  // directions away from both calls.
  const flags = Meta.MaximizeFlags ? [Meta.MaximizeFlags.BOTH] : [];
  const call = (name) => win[name](...(win[name].length ? flags : []));
  if (isMaximized(win)) call("unmaximize");
  win.move_frame(true, asked.x, asked.y);
  if (asked.maximized) call("maximize");
}

function isDrawn(win) {
  const { width, height } = win.get_frame_rect();
  return width > 0 && height > 0;
}

function isMaximized(win) {
  return win.is_maximized
    ? win.is_maximized()
    : win.maximized_horizontally && win.maximized_vertically;
}

function plain(rect) {
  return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
}

// --- Pure helpers: the same joining the app's shell does -------------------

// Fold one sample into the runs held on `state` (`_open`, `_done`, `_last`).
// `seen` is the application in use at `now`, or null. Samples of the same app
// join; a switch ends the old run where the new one starts; a sample after a
// gap, or with nothing in use, ends the run at the last sample that saw it.
function join(state, now, seen) {
  const gap = now - state._last;
  const continuous = state._last > 0 && gap >= 0 && gap <= MAX_GAP_MS;
  state._last = now;
  if (!continuous) close(state);
  if (!seen) {
    close(state);
    return;
  }
  const open = state._open;
  if (open && open.app === seen.app) {
    open.end = now;
    if (seen.title) open.title = seen.title;
    if (seen.name) open.name = seen.name;
    return;
  }
  if (open) {
    open.end = now;
    finish(state, open);
  }
  state._open = {
    app: seen.app,
    name: seen.name,
    title: seen.title,
    start: now,
    end: now,
  };
}

function close(state) {
  if (state._open) {
    finish(state, state._open);
    state._open = null;
  }
}

// A run of one sample has no length, and is dropped.
function finish(state, run) {
  if (run.end > run.start) state._done.push(run);
}

// Everything finished, plus what the open run has added since the last
// flush; the open run carries on from where this leaves it.
function take(state) {
  const out = state._done;
  state._done = [];
  const open = state._open;
  if (open && open.end > open.start) {
    out.push({ ...open });
    open.start = open.end;
  }
  return out;
}

function trimQueue(queue) {
  if (queue.length > MAX_QUEUE) queue.splice(0, queue.length - MAX_QUEUE);
}

function parseConfig(text) {
  let raw;
  try {
    raw = JSON.parse(text);
  } catch (e) {
    return null;
  }
  if (
    typeof raw?.endpoint !== "string" ||
    typeof raw?.token !== "string" ||
    !raw.token
  )
    return null;
  const endpoint = raw.endpoint.trim().replace(/\/+$/, "");
  if (!/^https?:\/\//.test(endpoint)) return null;
  return {
    endpoint,
    token: raw.token,
    device: typeof raw.device === "string" ? raw.device.trim() : "",
    fingerprint:
      typeof raw.fingerprint === "string"
        ? raw.fingerprint.replace(/:/g, "").trim().toLowerCase()
        : "",
  };
}

// Lower-case hex SHA-256 of a certificate's DER bytes.
function fingerprintOf(cert) {
  const der = cert.certificate;
  if (!der) return "";
  const bytes = der instanceof GLib.Bytes ? der : new GLib.Bytes(der);
  return GLib.compute_checksum_for_bytes(GLib.ChecksumType.SHA256, bytes) ?? "";
}
