//! KDE Plasma: the windows, asked of a script inside KWin.
//!
//! [`crate::linux`]'s watcher tells how KWin is handed a script and heard
//! from. That one stays loaded and reports as things change; a script cannot
//! be called from outside, so here each question is a script of its own:
//!
//! 1. a name of our own on the session bus, `app.jatayu.Places.pid<pid>_<n>`,
//!    serves [`Receiver`], from the first question on;
//! 2. the script is written where only this user can reach it, loaded under
//!    [`PLUGIN`] and run;
//! 3. it calls back, and that call is waited for, [`PATIENCE`] at most;
//! 4. it is unloaded and its file removed.
//!
//! Each question has a number, written into its script and sent back, so an
//! answer that comes after its question was given up on is not taken for the
//! answer to the next one. Only KWin's own bus connection is listened to.
//!
//! Everything is sent as strings, as by the watcher: KWin chooses the D-Bus
//! type of a number for itself. A window is one call, not a piece of one long
//! string, since a title may hold any separator; and a call takes nine values
//! at most (`callDBus` is declared with that many), so the flags share one
//! string and the four numbers of the frame another.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::message::Header;

use crate::linux::kde::{
    DBUS, DBUS_PATH, KWIN, SCRIPTING, SCRIPTING_PATH, choose_app_id, load_script, remove_script,
    write_script,
};
use crate::linux::{Bus, DesktopNames};
use crate::senses::{Field, Open, Rect, Senses};
use crate::{Error, Result};

/// The name KWin knows a question's script by. Not the watcher's, which
/// would be unloaded to make room.
const PLUGIN: &str = "jatayu-places";

/// Where [`Receiver`] is served, and the interface the scripts call.
const OBJECT_PATH: &str = "/app/jatayu/Places";
const INTERFACE: &str = "app.jatayu.Places";

/// How long KWin has to answer.
const PATIENCE: Duration = Duration::from_secs(1);

/// One question at a time in this process: the plugin name is one, so a
/// second question would unload the first's script before it had spoken.
static TURN: Mutex<()> = Mutex::new(());

/// What every script begins with. `@SERVICE@`, `@PATH@`, `@INTERFACE@` and
/// `@QUESTION@` are filled in by [`fill`]. Plain ES5, and `text` as in the
/// watcher's script: Plasma 5 hands some properties over as an
/// `ArrayBuffer`.
const PROLOGUE: &str = r#"// Jatayu: one question about the windows.
// Loaded over D-Bus by the app (jatayu-focus) and unloaded once answered.
var SERVICE = "@SERVICE@";
var PATH = "@PATH@";
var INTERFACE = "@INTERFACE@";
var QUESTION = "@QUESTION@";

function text(value) {
    if (value === undefined || value === null) {
        return "";
    }
    if (typeof value === "string") {
        return value;
    }
    if (typeof ArrayBuffer !== "undefined" && value instanceof ArrayBuffer) {
        return String.fromCharCode.apply(null, new Uint8Array(value));
    }
    return String(value);
}

// Plasma 6 has windowList(); Plasma 5 has clientList().
function every() {
    return workspace.windowList ? workspace.windowList() : workspace.clientList();
}
"#;

/// Reports every window, from the top of the stack down where KWin says how
/// they are stacked (`stackingOrder` is bottom to top), and then how many.
const LIST: &str = r#"
var windows = [];
var stacked = workspace.stackingOrder;
var i;
if (stacked) {
    for (i = stacked.length - 1; i >= 0; i--) {
        windows.push(stacked[i]);
    }
} else {
    windows = every();
}

var count = 0;
for (i = 0; i < windows.length; i++) {
    var w = windows[i];
    if (!w || !w.normalWindow || w.skipTaskbar) {
        continue;
    }
    // Plasma 5 before frameGeometry had geometry.
    var frame = w.frameGeometry || w.geometry;
    callDBus(SERVICE, PATH, INTERFACE, "Window",
        QUESTION,
        String(count),
        text(w.internalId),
        text(w.desktopFileName),
        text(w.resourceClass),
        text(w.caption),
        text(w.pid),
        (w.minimized ? "m" : "") + (w.active ? "a" : ""),
        frame ? [frame.x, frame.y, frame.width, frame.height].join(",") : "");
    count++;
}
callDBus(SERVICE, PATH, INTERFACE, "Done", QUESTION, String(count));
"#;

/// Brings the window `@ID@` forward and says whether it was there. Plasma 6
/// names the property `activeWindow`, Plasma 5 `activeClient`.
const RAISE: &str = r#"
var WANTED = "@ID@";
var windows = every();
var found = "0";
for (var i = 0; i < windows.length; i++) {
    var w = windows[i];
    if (w && text(w.internalId) === WANTED) {
        if (w.minimized) {
            w.minimized = false;
        }
        if (workspace.activeWindow !== undefined) {
            workspace.activeWindow = w;
        } else {
            workspace.activeClient = w;
        }
        found = "1";
        break;
    }
}
callDBus(SERVICE, PATH, INTERFACE, "Raised", QUESTION, found);
"#;

/// A script for one question: the prologue and `body`, filled in.
fn fill(body: &str, service: &str, question: &str) -> String {
    format!("{PROLOGUE}{body}")
        .replace("@SERVICE@", service)
        .replace("@PATH@", OBJECT_PATH)
        .replace("@INTERFACE@", INTERFACE)
        .replace("@QUESTION@", question)
}

/// Whether `id` looks like one of KWin's, a UUID. It goes into a script's
/// text, so nothing that could end the string it sits in is let through.
fn is_window_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '-' | '{' | '}'))
}

/// The script that raises `id`, unless the id is not one.
fn raise_script(id: &str, service: &str, question: &str) -> Option<String> {
    is_window_id(id).then(|| fill(RAISE, service, question).replace("@ID@", id))
}

/// A window as the script told of it.
#[derive(Debug, Clone, Default)]
struct Seen {
    id: String,
    desktop_file: String,
    resource_class: String,
    caption: String,
    pid: String,
    /// `m` when minimised, `a` when active.
    state: String,
    /// `x,y,width,height`.
    frame: String,
}

/// A frame as the script joined it. What cannot be read is zero.
fn rect(frame: &str) -> Rect {
    let mut parts = frame
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or_default());
    let mut next = || parts.next().unwrap_or_default();
    Rect { x: next(), y: next(), width: next(), height: next() }
}

/// The windows to offer, the active one first and the rest as reported.
///
/// Left out: this process's own; one whose id [`Senses::raise`] would refuse;
/// and one with neither an application nor a title, which has no name to be
/// asked for by.
fn open_windows(
    seen: impl IntoIterator<Item = Seen>,
    own_pid: u32,
    mut desktop_name: impl FnMut(&str) -> Option<String>,
) -> Vec<Open> {
    let mut windows: Vec<Open> = seen
        .into_iter()
        .filter(|window| window.pid.trim().parse::<u32>().ok() != Some(own_pid))
        .filter(|window| is_window_id(&window.id))
        .filter_map(|window| {
            let app_id =
                choose_app_id(&window.desktop_file, &window.resource_class).unwrap_or_default();
            let class = window.resource_class.trim();
            let name = desktop_name(&app_id)
                .or_else(|| (!class.is_empty()).then(|| class.to_owned()))
                .or_else(|| (!app_id.is_empty()).then(|| app_id.clone()))
                .or_else(|| {
                    Some(window.caption.trim().to_owned()).filter(|title| !title.is_empty())
                })?;
            let minimised = window.state.contains('m');
            Some(Open {
                id: window.id,
                app_id,
                name,
                title: window.caption,
                at: if minimised { Rect::default() } else { rect(&window.frame) },
                front: window.state.contains('a'),
            })
        })
        .collect();
    // A stable sort, so the others keep the order of the stack.
    windows.sort_by_key(|window| !window.front);
    windows
}

/// What has been said in answer to the question now being asked.
#[derive(Debug, Default)]
struct Heard {
    /// KWin's unique name on the bus: the only sender listened to.
    kwin: String,
    /// The number of the question; empty between questions.
    question: String,
    /// By their place in the script's list, since the calls may be handled
    /// out of order.
    windows: BTreeMap<usize, Seen>,
    /// How many windows the script said it sent.
    count: Option<usize>,
    /// Whether the window to raise was there.
    found: Option<bool>,
}

impl Heard {
    /// Whether a call from `sender` answering `question` is to be believed.
    fn takes(&self, sender: Option<&str>, question: &str) -> bool {
        sender == Some(self.kwin.as_str()) && !self.question.is_empty() && question == self.question
    }
}

/// What the receiver and the one waiting for it share.
#[derive(Debug, Default)]
struct Shared {
    heard: Mutex<Heard>,
    said: Condvar,
}

impl Shared {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Note what KWin said, if it is KWin answering the current question.
    fn hear(&self, header: &Header<'_>, question: &str, note: impl FnOnce(&mut Heard)) {
        let sender = header.sender().map(|sender| sender.as_str());
        let mut heard = self.heard();
        if !heard.takes(sender, question) {
            tracing::debug!(?sender, question, "ignored a late answer, or one not from KWin");
            return;
        }
        note(&mut heard);
        self.said.notify_all();
    }
}

/// What the scripts call. Served on zbus's own thread.
struct Receiver {
    shared: Arc<Shared>,
}

#[zbus::interface(name = "app.jatayu.Places")]
impl Receiver {
    /// One window, the `index`th of the list.
    #[allow(clippy::too_many_arguments)]
    fn window(
        &self,
        #[zbus(header)] header: Header<'_>,
        question: String,
        index: String,
        id: String,
        desktop_file: String,
        resource_class: String,
        caption: String,
        pid: String,
        state: String,
        frame: String,
    ) {
        let Ok(index) = index.parse::<usize>() else { return };
        let seen = Seen { id, desktop_file, resource_class, caption, pid, state, frame };
        self.shared.hear(&header, &question, |heard| {
            heard.windows.insert(index, seen);
        });
    }

    /// The list is over: it had `count` windows.
    fn done(&self, #[zbus(header)] header: Header<'_>, question: String, count: String) {
        let Ok(count) = count.parse::<usize>() else { return };
        self.shared.hear(&header, &question, |heard| heard.count = Some(count));
    }

    /// `found` is "1" when the window was there to raise.
    fn raised(&self, #[zbus(header)] header: Header<'_>, question: String, found: String) {
        self.shared.hear(&header, &question, |heard| heard.found = Some(found == "1"));
    }
}

/// This process's bus name, for the `n`th connection it made. Numbered, so
/// that one made after a failure does not ask for a name the last still holds.
fn service_name(pid: u32, n: u64) -> String {
    format!("app.jatayu.Places.pid{pid}_{n}")
}

/// The connection KWin answers on.
struct Link {
    /// Owns the bus name and serves [`Receiver`] for as long as it is open.
    _serving: Connection,
    /// Calls out, over a clone of the same connection.
    calls: Bus,
    service: String,
    shared: Arc<Shared>,
}

impl Link {
    fn open() -> Result<Self> {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let shared = Arc::new(Shared::default());
        let service = service_name(std::process::id(), MADE.fetch_add(1, Ordering::Relaxed));
        let serving = zbus::blocking::connection::Builder::session()
            .and_then(|builder| builder.method_timeout(PATIENCE).name(service.as_str()))
            .and_then(|builder| {
                builder.serve_at(OBJECT_PATH, Receiver { shared: Arc::clone(&shared) })
            })
            .and_then(|builder| builder.build())
            .map_err(|e| {
                Error::Unavailable(format!("could not serve answers on the session bus: {e}"))
            })?;
        let calls = Bus::session_with(serving.clone());
        Ok(Self { _serving: serving, calls, service, shared })
    }

    /// Run the script `script` makes of our bus name and the question's
    /// number, and wait until `answered`.
    fn ask<T>(
        &mut self,
        script: impl FnOnce(&str, &str) -> String,
        answered: impl Fn(&Heard) -> bool,
        take: impl FnOnce(&mut Heard) -> T,
    ) -> Result<T> {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        let question = ASKED.fetch_add(1, Ordering::Relaxed).to_string();

        // Asked every time: a restarted KWin has a new name.
        let kwin: String = self.calls.call_for(DBUS, DBUS_PATH, DBUS, "GetNameOwner", &(KWIN,))?;
        *self.shared.heard() = Heard { kwin, question: question.clone(), ..Heard::default() };

        let text = script(&self.service, &question);
        let file = write_script(&self.service, &text).map_err(|(path, e)| {
            Error::Failed(format!("could not write the KWin script to {}: {e}", path.display()))
        })?;
        let loaded = load_script(&mut self.calls, &file, PLUGIN, "places");

        // KWin reads the file after `run` has returned, so it stays until the
        // script has spoken or is given up on.
        let answer = loaded.and_then(|()| {
            let (mut heard, waited) = self
                .shared
                .said
                .wait_timeout_while(self.shared.heard(), PATIENCE, |heard| !answered(heard))
                .unwrap_or_else(PoisonError::into_inner);
            if waited.timed_out() && !answered(&heard) {
                return Err(Error::Failed(String::from("KWin’s script did not answer")));
            }
            let answer = take(&mut heard);
            heard.question.clear();
            Ok(answer)
        });

        let unloaded: Result<bool> =
            self.calls.call_for(KWIN, SCRIPTING_PATH, SCRIPTING, "unloadScript", &(PLUGIN,));
        if let Err(e) = unloaded {
            tracing::debug!(error = %e, "could not unload the KWin places script");
        }
        remove_script(&file);
        answer
    }
}

pub(super) struct Kde {
    /// Made on the first question, and again after one that failed.
    link: Option<Link>,
    names: DesktopNames,
}

impl Kde {
    /// Opens nothing.
    pub(super) fn new() -> Self {
        Self { link: None, names: DesktopNames::new() }
    }

    /// [`Link::ask`], with whatever went wrong put in words for the person.
    fn ask<T>(
        &mut self,
        script: impl FnOnce(&str, &str) -> String,
        answered: impl Fn(&Heard) -> bool,
        take: impl FnOnce(&mut Heard) -> T,
    ) -> Result<T> {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let link = match self.link.take() {
            Some(link) => Ok(link),
            None => Link::open(),
        };
        let answer = link.and_then(|mut link| {
            let answer = link.ask(script, answered, take)?;
            // Kept only after an answer: a connection that has died cannot
            // be told from a KWin that said nothing.
            self.link = Some(link);
            Ok(answer)
        });
        answer.map_err(|e| {
            tracing::debug!(error = %e, "KWin was not heard from");
            unheard()
        })
    }
}

/// What the person is told when KWin cannot be asked.
fn unheard() -> Error {
    Error::Unavailable(String::from("KDE didn’t say which windows are open."))
}

impl Senses for Kde {
    fn windows(&mut self) -> Result<Vec<Open>> {
        let seen = self.ask(
            |service, question| fill(LIST, service, question),
            |heard| heard.count.is_some_and(|count| heard.windows.len() >= count),
            |heard| std::mem::take(&mut heard.windows),
        )?;
        Ok(open_windows(seen.into_values(), std::process::id(), |app_id| self.names.name(app_id)))
    }

    fn raise(&mut self, id: &str) -> Result<()> {
        let gone = || Error::Failed(String::from("That window is no longer open."));
        // An id that is not one of KWin's names no window, and is never
        // written into a script.
        if !is_window_id(id) {
            return Err(gone());
        }
        let found = self.ask(
            |service, question| raise_script(id, service, question).unwrap_or_default(),
            |heard| heard.found.is_some(),
            |heard| heard.found == Some(true),
        )?;
        if found { Ok(()) } else { Err(gone()) }
    }

    /// Always [`Field::Unknown`]: KWin says whether an input method is active,
    /// not where the field is or whether it is secret, and a guess is worse
    /// than no answer, since something is typed on the strength of this.
    fn field(&mut self) -> Result<Field> {
        Ok(Field::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "{0a1b2c3d-1111-2222-3333-444455556666}";

    fn seen(id: &str, class: &str, state: &str) -> Seen {
        Seen {
            id: id.to_owned(),
            resource_class: class.to_owned(),
            pid: String::from("7"),
            state: state.to_owned(),
            frame: String::from("10,20,300.5,400"),
            ..Seen::default()
        }
    }

    #[test]
    fn the_scripts_call_this_process_back() {
        let service = "app.jatayu.Places.pid42_0";
        for script in [fill(LIST, service, "3"), raise_script(ID, service, "3").unwrap()] {
            assert!(script.contains(r#"var SERVICE = "app.jatayu.Places.pid42_0";"#));
            assert!(script.contains(r#"var PATH = "/app/jatayu/Places";"#));
            assert!(script.contains(r#"var INTERFACE = "app.jatayu.Places";"#));
            assert!(script.contains(r#"var QUESTION = "3";"#));
            assert!(script.contains("callDBus(SERVICE, PATH, INTERFACE, "));
            assert!(!script.contains('@'), "a placeholder was left unfilled");
        }
        assert_eq!(INTERFACE, "app.jatayu.Places");
        assert_eq!(service_name(42, 0), service);
    }

    #[test]
    fn the_scripts_speak_both_plasma_versions() {
        assert!(PROLOGUE.contains("workspace.windowList()"));
        assert!(PROLOGUE.contains("workspace.clientList()"));
        assert!(LIST.contains("workspace.stackingOrder"));
        assert!(LIST.contains("w.frameGeometry || w.geometry"));
        assert!(RAISE.contains("workspace.activeWindow = w"));
        assert!(RAISE.contains("workspace.activeClient = w"));
    }

    #[test]
    fn a_window_is_nine_values_which_is_all_a_call_takes() {
        let call = LIST.split("\"Window\",").nth(1).and_then(|rest| rest.split(");\n").next());
        let lines = call.unwrap_or_default().trim().lines().count();
        assert_eq!(lines, 9, "one value a line, as Receiver::window takes them");
    }

    #[test]
    fn an_id_with_anything_else_in_it_is_refused() {
        assert!(raise_script(ID, "s", "1").unwrap().contains(&format!("var WANTED = \"{ID}\";")));
        for id in ["", "\"; workspace.x = 1; \"", "abc\\", "12 34", "@ID@", "window-1"] {
            assert!(raise_script(id, "s", "1").is_none(), "{id:?}");
        }
    }

    #[test]
    fn only_kwin_answering_this_question_is_heard() {
        let mut heard =
            Heard { kwin: String::from(":1.5"), question: String::from("4"), ..Heard::default() };
        assert!(heard.takes(Some(":1.5"), "4"));
        assert!(!heard.takes(Some(":1.5"), "3"));
        assert!(!heard.takes(Some(":1.9"), "4"));
        assert!(!heard.takes(None, "4"));
        heard.question.clear();
        assert!(!heard.takes(Some(":1.5"), ""));
    }

    #[test]
    fn what_was_reported_becomes_open_windows() {
        let own = Seen { pid: String::from("99"), ..seen("{aa}", "jatayu", "") };
        let mut editor = seen("{bb}", "Kate", "");
        editor.desktop_file = String::from("org.kde.kate.desktop");
        editor.caption = String::from("notes, and | more");
        let windows = open_windows(
            [own, seen("{cc}", "Steam", "m"), editor, seen("{dd}", "konsole", "a")],
            99,
            |app_id| (app_id == "org.kde.kate").then(|| String::from("Kate")),
        );

        let ids: Vec<&str> = windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["{dd}", "{cc}", "{bb}"], "the active one first, our own left out");
        assert!(windows[0].front && !windows[1].front);
        assert_eq!(windows[0].at, Rect { x: 10.0, y: 20.0, width: 300.5, height: 400.0 });
        assert_eq!(windows[1].at, Rect::default(), "minimised");
        assert_eq!((windows[1].app_id.as_str(), windows[1].name.as_str()), ("steam", "Steam"));
        assert_eq!(windows[2].app_id, "org.kde.kate");
        assert_eq!(windows[2].name, "Kate");
        assert_eq!(windows[2].title, "notes, and | more");
    }

    #[test]
    fn a_name_is_never_empty() {
        let mut titled = seen("{aa}", "", "");
        titled.caption = String::from("Untitled");
        let windows = open_windows([titled, seen("{bb}", "", "")], 99, |_| None);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].name, "Untitled");
    }

    #[test]
    fn unreadable_numbers_are_zero() {
        assert_eq!(rect("x,2,NaN"), Rect { x: 0.0, y: 2.0, width: 0.0, height: 0.0 });
        assert_eq!(rect(""), Rect::default());
        let odd = Seen { pid: String::from("?"), ..seen("{aa}", "kate", "") };
        assert_eq!(open_windows([odd], 99, |_| None).len(), 1);
    }

    #[test]
    fn the_field_is_never_guessed() {
        assert_eq!(Kde::new().field().unwrap(), Field::Unknown);
    }
}
