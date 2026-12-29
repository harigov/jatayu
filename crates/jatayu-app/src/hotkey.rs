//! The keys that reach Jatayu from anywhere on the desktop.
//!
//! Four of them. One raises the window with the palette open: the difference
//! between "the app has a palette" and "there is somewhere to put a
//! thought", because the second one has to work while somebody is looking at
//! a different application entirely. The second is writing help over text
//! selected in whatever application that is -- see [`crate::writing`]. The
//! third is voice typing into whatever text field has the keyboard -- see
//! [`crate::voicetyping`]. The fourth starts a spoken conversation with the
//! assistant from anywhere -- see [`crate::talk`]. Those two care when the
//! key is let go as well as when it is pressed, because either can be held
//! to talk.
//!
//! # Why the palette raises the window rather than drawing its own
//!
//! A palette in a window of its own -- appearing over whatever is in front,
//! never taking focus from it -- is the better end state and is deliberately
//! not what this does yet. Its own window would need its own copy of the
//! action table and its own answer to what "the open shelf" means. That is a
//! feature, not a detail, and it is worth building once the in-window palette
//! has settled what belongs in it. (Writing help does have a window of its
//! own, because it has nothing to share with the main one: a selection in,
//! a rewrite out.)
//!
//! # Two ways of claiming a key, and Fn
//!
//! Everywhere but Wayland, `tauri-plugin-global-shortcut` claims the
//! combination directly: a hotkey on Windows and macOS, a passive grab on
//! X11.
//!
//! Wayland has no protocol for an application to claim a global key at all.
//! The plugin's X11 grab does "succeed" there -- on Xwayland -- and then only
//! fires while an X11 window happens to have the keyboard, which is to say
//! almost never. So on Wayland the keys go through the desktop's
//! `GlobalShortcuts` portal instead ([`crate::portal::Shortcuts`]), which
//! asks the person once, in the desktop's own dialog, and then tells this
//! process whenever they are pressed. The desktop keeps the binding from
//! then on, and what this module reports as the key is what the desktop says
//! it is. A different combination is chosen in the desktop's settings, or on
//! GNOME, whose settings do not show Jatayu's keys, asked for from here with
//! [`choose`] and confirmed in the same dialog.
//!
//! Fn on its own is neither's. On a Mac the keyboard's events are watched for
//! it (`macos/fn_key.rs`); elsewhere it cannot be heard, and an F-key on its
//! own is the nearest thing.
//!
//! # Choosing a key by pressing it
//!
//! Settings records a shortcut by having it pressed, and the page hears most
//! of them itself. It cannot hear the ones claimed here, which the system
//! hands to this process instead of to the window, or Fn on its own, which
//! WebKit does not report. So while Settings is recording ([`record`]) a key
//! claimed here does nothing but say what it is ([`PRESSED_EVENT`]), and on a
//! Mac Fn is listened for in this application's own window.
//!
//! A Wayland desktop without the portal leaves the keys unclaimed: nothing is
//! grabbed through Xwayland, which would only look as if it worked. That is reported
//! to the settings pane as a fact about this desktop, and the tray remains
//! the way in. Nothing else depends on a key being claimed.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jatayu_service::error::{CommandError, CommandResult};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(target_os = "linux"))]
mod no_portal;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use other as platform;
#[cfg(any(test, target_os = "macos"))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod fn_watch;

/// The event the interface listens for. Its other half is `onPalette` in
/// `ui/src/lib/api.ts`.
pub const PALETTE_EVENT: &str = "jatayu://palette";

/// A key claimed here was pressed while Settings was recording a shortcut: its
/// combination, as [`parse`] reads it. Its other half is `onShortcutPressed` in
/// `ui/src/lib/api.ts`.
pub const PRESSED_EVENT: &str = "jatayu://shortcut-pressed";

/// How long a recording may last before the keys do what they do again,
/// should the page never say that it is over.
const RECORDING: Duration = Duration::from_secs(60);

/// How long after a recording is over its key still does nothing: it is most
/// likely still down, and a held key is pressed again and again.
const SETTLING: Duration = Duration::from_secs(1);

/// A key this module claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Binding {
    Palette,
    Writing,
    VoiceTyping,
    Talk,
}

impl Binding {
    /// The id a portal files it under, and the name it has in a log line.
    fn id(self) -> &'static str {
        match self {
            Binding::Palette => "palette",
            Binding::Writing => "writing",
            Binding::VoiceTyping => "voice-typing",
            Binding::Talk => "talk",
        }
    }

    /// Whether letting go of the key means anything: the two that can be
    /// held to talk.
    fn hears_release(self) -> bool {
        matches!(self, Binding::VoiceTyping | Binding::Talk)
    }
}

/// What is claimed unless somebody chooses otherwise.
///
/// `Ctrl`/`Cmd` and `Shift` and space. Space because the gesture it borrows
/// from is Spotlight's, and the two modifiers because the unshifted version is
/// taken by an input-method switcher on most desktops -- claiming that one
/// would break typing in another language, which is a worse outcome than
/// having no hotkey.
const DEFAULT_PALETTE: &str = "Ctrl+Shift+Space";

/// Where the palette's key is kept, when it is another.
const PALETTE_FILE: &str = "palette.json";

/// The palette's key as it is kept. A desktop that keeps the keys itself has
/// its own record of what was chosen for this one -- see `linux.rs` -- and
/// this is left as it was.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct PaletteConfig {
    /// The accelerator, as it was chosen.
    shortcut: String,
}

impl Default for PaletteConfig {
    fn default() -> Self {
        Self { shortcut: DEFAULT_PALETTE.into() }
    }
}

/// What is claimed for the palette: the key chosen, or the default when none
/// was or it no longer parses.
fn palette_shortcut() -> Shortcut {
    combination(&crate::machine_config::load::<PaletteConfig>(PALETTE_FILE).shortcut)
        .unwrap_or_else(|_| default_palette())
}

fn default_palette() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
}

/// Writing help's key unless somebody chooses another: `Ctrl+Alt+Space`.
///
/// Beside the palette's, for the same reason that one has two modifiers. Not
/// `Cmd+Option` anything on macOS, where that is "close every window" in half
/// the applications somebody would select text in.
pub const DEFAULT_WRITING: &str = "Ctrl+Alt+Space";

/// Why Fn is refused where it is.
const NO_FN: &str = "Fn isn’t heard on this system; an F-key works on its own, like F9";

/// Whether this is Fn on its own, which [`platform`] claims rather than the
/// plugin.
pub fn is_fn(shortcut: &Shortcut) -> bool {
    shortcut.key == Code::Fn
}

/// Whether a key types nothing, and so can be claimed with no modifier.
fn is_function_key(key: Code) -> bool {
    use Code::*;
    matches!(
        key,
        F1 | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
    )
}

/// Parse an accelerator -- `Ctrl+Alt+Space`, `F9`, or `Fn` on a Mac -- or say
/// why not.
///
/// At least one of Ctrl, Alt or Super unless it is a function key, because a
/// letter claimed for the whole desktop -- bare or shifted -- is a letter
/// that can no longer be typed.
pub fn parse(accelerator: &str) -> Result<Shortcut, String> {
    parse_beside(accelerator, palette_shortcut())
}

/// [`parse`], where the palette's key is `palette`.
fn parse_beside(accelerator: &str, palette: Shortcut) -> Result<Shortcut, String> {
    let shortcut = combination(accelerator)?;
    if shortcut == palette {
        return Err("that is already the palette’s shortcut".into());
    }
    Ok(shortcut)
}

/// [`parse`], for a desktop where the palette's key may be another by now.
fn combination(accelerator: &str) -> Result<Shortcut, String> {
    if ["fn", "globe"].contains(&accelerator.trim().to_ascii_lowercase().as_str()) {
        return if platform::HEARS_FN {
            Ok(Shortcut::new(None, Code::Fn))
        } else {
            Err(NO_FN.into())
        };
    }
    let shortcut: Shortcut = accelerator
        .trim()
        .parse()
        .map_err(|e| format!("{accelerator:?} isn’t a key combination: {e}"))?;
    // Shift alone does not count: Shift+A is how a capital A is typed.
    if !shortcut.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
        && !is_function_key(shortcut.key)
    {
        return Err("a shortcut for the whole desktop needs Ctrl, Alt or Super, or an F-key".into());
    }
    Ok(shortcut)
}

/// How a shortcut should be written on screen: `Ctrl+Alt+Space`, or the
/// macOS glyphs.
pub fn describe(shortcut: &Shortcut) -> String {
    let mut parts: Vec<String> = Vec::new();
    let m = shortcut.mods;
    if m.contains(Modifiers::CONTROL) {
        parts.push(platform::CONTROL.into());
    }
    if m.contains(Modifiers::ALT) {
        parts.push(platform::ALT.into());
    }
    if m.contains(Modifiers::SHIFT) {
        parts.push(platform::SHIFT.into());
    }
    if m.contains(Modifiers::SUPER) {
        parts.push(platform::SUPER.into());
    }
    parts.push(key_name(shortcut));
    parts.join(platform::JOIN)
}

/// `shortcut` as [`parse`] reads it, whatever the platform: what is stored,
/// where [`describe`] is what is shown.
fn accelerator(shortcut: &Shortcut) -> String {
    let m = shortcut.mods;
    let mut parts: Vec<String> = [
        (Modifiers::CONTROL, "Ctrl"),
        (Modifiers::ALT, "Alt"),
        (Modifiers::SHIFT, "Shift"),
        (Modifiers::SUPER, "Super"),
    ]
    .into_iter()
    .filter(|(modifier, _)| m.contains(*modifier))
    .map(|(_, name)| name.to_string())
    .collect();
    parts.push(key_name(shortcut));
    parts.join("+")
}

/// The key of a combination, without its modifiers: `M`, `5`, `Space`.
fn key_name(shortcut: &Shortcut) -> String {
    let key = shortcut.key.to_string();
    key.strip_prefix("Key").or_else(|| key.strip_prefix("Digit")).unwrap_or(&key).to_string()
}

// ---- the state --------------------------------------------------------------

/// Which keys are wanted, and how they are being claimed.
#[derive(Default)]
pub struct Hotkeys {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    palette: bool,
    /// The palette's key, once it has been read: see [`palette_shortcut`].
    palette_key: Option<Shortcut>,
    writing: Option<Shortcut>,
    voice_typing: Option<Shortcut>,
    talk: Option<Shortcut>,
    portal: platform::Portal,
    /// Settings is recording a shortcut, until then: see [`record`].
    recording: Option<Instant>,
    /// The keys whose press was acted on and that have not been let go of.
    down: HashSet<Binding>,
}

/// What the settings pane draws for one key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    /// Somebody wants it claimed.
    pub on: bool,
    /// The desktop says it is.
    pub registered: bool,
    /// The combination, as it should be written on screen -- the desktop's
    /// own answer where it keeps the binding.
    pub shortcut: String,
    /// `true` where the desktop keeps the binding and a different key is
    /// chosen in its settings rather than here.
    pub desktop_managed: bool,
    /// The desktop keeps it, but can be asked for a different key from here
    /// ([`choose`]), and has the person confirm it.
    pub asks_desktop: bool,
    /// Why it is not claimed, when somebody wants it and it is not.
    pub problem: Option<String>,
    /// This desktop lets no application take a key: no switch changes that.
    pub unavailable: bool,
    /// Where it is, what a shortcut made in the system's own settings runs to
    /// open Jatayu.
    pub command: Option<String>,
}

impl Inner {
    /// Whether somebody wants `binding` to do something.
    fn wanted(&self, binding: Binding) -> bool {
        match binding {
            Binding::Palette => self.palette,
            Binding::Writing => self.writing.is_some(),
            Binding::VoiceTyping => self.voice_typing.is_some(),
            Binding::Talk => self.talk.is_some(),
        }
    }

    /// The combination `binding` is claimed with through the plugin.
    fn shortcut(&self, binding: Binding) -> Option<Shortcut> {
        match binding {
            Binding::Palette => self.palette_key,
            Binding::Writing => self.writing,
            Binding::VoiceTyping => self.voice_typing,
            Binding::Talk => self.talk,
        }
    }

    /// How `binding`'s combination is written on screen, where this process
    /// rather than the desktop decides it.
    fn described(&self, binding: Binding) -> String {
        match binding {
            Binding::Palette => describe(&self.palette_key.unwrap_or_else(default_palette)),
            Binding::Writing => self.writing.as_ref().map(describe).unwrap_or_default(),
            Binding::VoiceTyping => self.voice_typing.as_ref().map(describe).unwrap_or_default(),
            Binding::Talk => self.talk.as_ref().map(describe).unwrap_or_default(),
        }
    }

    fn is_recording(&self, now: Instant) -> bool {
        self.recording.is_some_and(|until| now < until)
    }

    /// Whether a key that was pressed or let go of is only being recorded.
    /// Letting go of one that was acted on when it was pressed is not: the
    /// microphone it opened is still listening.
    fn only_recorded(&mut self, binding: Binding, pressed: bool, now: Instant) -> bool {
        let recording = self.is_recording(now);
        if pressed {
            if !recording && self.wanted(binding) {
                self.down.insert(binding);
            }
            recording
        } else {
            !self.down.remove(&binding) && recording
        }
    }
}

const ALL: [Binding; 4] = [Binding::Palette, Binding::Writing, Binding::VoiceTyping, Binding::Talk];

/// The combination kept for one of the keys that have settings of their own,
/// whether it is switched on or not. The palette's is [`palette_shortcut`].
fn kept(binding: Binding) -> String {
    match binding {
        Binding::Palette => DEFAULT_PALETTE.into(),
        Binding::Writing => crate::writing::load_config().shortcut,
        Binding::VoiceTyping => crate::voicetyping::load_config().shortcut,
        Binding::Talk => crate::talk::load_config().shortcut,
    }
}

/// Which of the others has `shortcut`, that the palette would take. One that is
/// switched off counts: it could not be switched on again without a key.
fn taken_from_palette(shortcut: Shortcut, kept: impl Fn(Binding) -> String) -> Option<Binding> {
    ALL.into_iter()
        .filter(|b| *b != Binding::Palette)
        .find(|b| combination(&kept(*b)).is_ok_and(|theirs| theirs == shortcut))
}

/// `binding`, in a sentence about whose key something is.
fn whose(binding: Binding) -> &'static str {
    match binding {
        Binding::Palette => "the command palette’s",
        Binding::Writing => "writing help’s",
        Binding::VoiceTyping => "voice typing’s",
        Binding::Talk => "the voice assistant’s",
    }
}

/// What `apply` decided to do through the plugin, done once the lock is
/// released: registering and unregistering wait on the main thread, which
/// may itself be waiting on the lock.
enum PluginStep {
    Nothing,
    Claim(Shortcut, Binding),
    Release(Shortcut),
}

impl Hotkeys {
    pub fn status(&self, app: &AppHandle, binding: Binding) -> KeyStatus {
        let (on, shortcut, shortcut_text) = {
            let inner = self.inner.lock().expect("hotkeys lock");
            if let Some(status) = platform::status(&inner, binding) {
                return status;
            }
            (inner.wanted(binding), inner.shortcut(binding), inner.described(binding))
        };
        if shortcut.as_ref().is_some_and(is_fn) {
            let problem = on.then(platform::fn_problem).flatten();
            return KeyStatus {
                on,
                registered: on && problem.is_none(),
                shortcut: shortcut_text,
                desktop_managed: false,
                asks_desktop: false,
                problem,
                unavailable: false,
                command: None,
            };
        }
        // Asked of the plugin with the lock released, as everything the
        // plugin is asked is -- see `PluginStep`.
        let registered = on && shortcut.is_some_and(|s| app.global_shortcut().is_registered(s));
        KeyStatus {
            on,
            registered,
            shortcut: shortcut_text,
            desktop_managed: false,
            asks_desktop: false,
            problem: (on && !registered)
                .then(|| "this desktop didn’t grant that key; the tray is the way in".into()),
            unavailable: false,
            command: None,
        }
    }

    /// Wait -- briefly -- for the desktop to answer whatever the next
    /// `set_*` call asks of it. Call before that call, await after it.
    ///
    /// Only the portal answers later than the call itself; the plugin has
    /// answered by the time `set_*` returns. A rebinding the person has
    /// already agreed to is answered at once, so the wait is short except
    /// the first time, when the desktop's dialog is waiting on them -- and
    /// that is not worth holding a settings pane up for.
    // Not an `async fn`: on Linux the lock is taken now, before the call it
    // waits on, not when the future is first polled.
    pub fn answer(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        platform::answer(&self.inner.lock().expect("hotkeys lock").portal)
    }

    /// Whether a key being let go is reported as well as its being pressed:
    /// always through the plugin, and through the portal where the desktop
    /// sends `Deactivated`. Holding voice typing's key to talk needs it.
    pub fn reports_releases(&self) -> bool {
        platform::reports_releases(&self.inner.lock().expect("hotkeys lock").portal)
    }

    pub fn is_registered(&self, app: &AppHandle, binding: Binding) -> bool {
        self.status(app, binding).registered
    }

    /// Claim the palette's key, or give it back.
    pub fn set_palette(&self, app: &AppHandle, on: bool) -> CommandResult<()> {
        let key = palette_shortcut();
        let step = {
            let mut inner = self.inner.lock().expect("hotkeys lock");
            inner.palette = on;
            inner.palette_key.get_or_insert(key);
            Self::plan(&mut inner, Binding::Palette)
        };
        Self::run(app, step)
    }

    /// Claim another key for the palette, and keep it. One the system does not
    /// grant is not kept, and the one before is claimed again: the palette's
    /// key is the way back to a window that has been hidden.
    fn change_palette(&self, app: &AppHandle, accelerator: &str) -> CommandResult<()> {
        let invalid = |why: String| CommandError::new("invalid", why);
        let shortcut = combination(accelerator).map_err(invalid)?;
        // It is let go of too late, and pressed with too much else.
        if is_fn(&shortcut) {
            return Err(invalid("Fn is for talking; choose another key".into()));
        }
        if let Some(theirs) = taken_from_palette(shortcut, kept) {
            return Err(invalid(format!("that is already {} shortcut", whose(theirs))));
        }
        let before = self.inner.lock().expect("hotkeys lock").palette_key;
        if before == Some(shortcut) && self.is_registered(app, Binding::Palette) {
            return Ok(());
        }
        self.set_chosen(app, Binding::Palette, Some(shortcut))?;
        if !self.is_registered(app, Binding::Palette) {
            self.set_chosen(app, Binding::Palette, before)?;
            return Err(CommandError::new(
                "refused",
                "something else has that shortcut, so nothing has changed",
            ));
        }
        crate::machine_config::save(
            PALETTE_FILE,
            &PaletteConfig { shortcut: self::accelerator(&shortcut) },
        )
        .map_err(|e| {
            CommandError::new(
                "hotkey",
                format!("the shortcut works, but couldn’t be saved for next time: {e}"),
            )
        })
    }

    /// Claim writing help's key -- `None` gives it back.
    pub fn set_writing(&self, app: &AppHandle, shortcut: Option<Shortcut>) -> CommandResult<()> {
        self.set_chosen(app, Binding::Writing, shortcut)
    }

    /// Claim voice typing's key -- `None` gives it back. Unlike the other two it
    /// hears the key let go as well, so that it can be held to talk.
    pub fn set_voice_typing(
        &self,
        app: &AppHandle,
        shortcut: Option<Shortcut>,
    ) -> CommandResult<()> {
        self.set_chosen(app, Binding::VoiceTyping, shortcut)
    }

    /// Claim the talk key -- `None` gives it back. Like voice typing's, it
    /// hears the key let go too, so that it can be held to talk.
    pub fn set_talk(&self, app: &AppHandle, shortcut: Option<Shortcut>) -> CommandResult<()> {
        self.set_chosen(app, Binding::Talk, shortcut)
    }

    /// Claim `binding`'s key as the combination somebody chose for it, or give
    /// it back with `None`.
    fn set_chosen(
        &self,
        app: &AppHandle,
        binding: Binding,
        shortcut: Option<Shortcut>,
    ) -> CommandResult<()> {
        let (old, step) = {
            let mut inner = self.inner.lock().expect("hotkeys lock");
            let slot = match binding {
                Binding::Writing => &mut inner.writing,
                Binding::VoiceTyping => &mut inner.voice_typing,
                Binding::Talk => &mut inner.talk,
                Binding::Palette => &mut inner.palette_key,
            };
            let old = std::mem::replace(slot, shortcut);
            let through_plugin = platform::through_plugin(&inner.portal);
            // The plugin claims by combination, so a changed one is the old
            // given back before the new is claimed.
            let old = old.filter(|old| through_plugin && Some(*old) != shortcut);
            (old, Self::plan(&mut inner, binding))
        };
        if let Some(old) = old {
            Self::run(app, PluginStep::Release(old))?;
        }
        Self::run(app, step)
    }

    /// Decide what claiming `binding` as `inner` now wants takes. Through
    /// the portal that is done here, and quickly -- sending a request, not
    /// waiting on it; through the plugin it is handed back to be done once
    /// the lock is released.
    fn plan(inner: &mut Inner, binding: Binding) -> PluginStep {
        // Through the portal -- see `platform::plan` -- there is nothing for
        // the plugin to do.
        if platform::plan(inner) {
            return PluginStep::Nothing;
        }
        match inner.shortcut(binding) {
            None => PluginStep::Nothing,
            Some(shortcut) if inner.wanted(binding) => PluginStep::Claim(shortcut, binding),
            Some(shortcut) => PluginStep::Release(shortcut),
        }
    }

    fn run(app: &AppHandle, step: PluginStep) -> CommandResult<()> {
        let plugin = app.global_shortcut();
        match step {
            PluginStep::Nothing => Ok(()),
            // Not the plugin's, which has no such key.
            PluginStep::Release(shortcut) if is_fn(&shortcut) => {
                platform::release_fn(app);
                Ok(())
            }
            PluginStep::Claim(shortcut, binding) if is_fn(&shortcut) => {
                platform::claim_fn(app, binding);
                Ok(())
            }
            PluginStep::Release(shortcut) => {
                if plugin.is_registered(shortcut) {
                    plugin
                        .unregister(shortcut)
                        .map_err(|e| CommandError::new("hotkey", e.to_string()))?;
                }
                Ok(())
            }
            PluginStep::Claim(shortcut, binding) => {
                if plugin.is_registered(shortcut) {
                    return Ok(());
                }
                let handle = app.clone();
                let outcome =
                    plugin.on_shortcut(shortcut, move |_app, _shortcut, event: ShortcutEvent| {
                        let pressed = event.state() == ShortcutState::Pressed;
                        // Press, not release, for the palette and writing help.
                        // Both arrive, and acting on each would open the palette
                        // and immediately close it again.
                        //
                        // Voice typing and the talk key hear both: either can
                        // be held to talk. Some platforms repeat a held key's
                        // Pressed event; `voicetyping::key` and `talk::key` are
                        // told about that, so nothing is filtered here.
                        if !pressed && !binding.hears_release() {
                            return;
                        }
                        activate(&handle, binding, pressed, None, None, Instant::now());
                    });
                if let Err(e) = outcome {
                    tracing::info!(
                        key = binding.id(),
                        error = %e,
                        "this desktop did not grant the global shortcut; the tray is the way in"
                    );
                }
                Ok(())
            }
        }
    }
}

/// Ask the desktop that keeps `binding` for a different key, and wait for the
/// person to confirm it in the desktop's dialog -- which may be a while. Where
/// no desktop keeps them, this is how the palette's is changed; the others are
/// changed with the rest of their own settings.
pub async fn choose(
    app: &AppHandle,
    binding: Binding,
    accelerator: &str,
) -> CommandResult<KeyStatus> {
    let hotkeys = app.state::<Hotkeys>();
    let ours = platform::through_plugin(&hotkeys.inner.lock().expect("hotkeys lock").portal);
    if binding == Binding::Palette && ours {
        hotkeys.change_palette(app, accelerator)?;
    } else {
        platform::choose(app, binding, accelerator).await?;
    }
    Ok(hotkeys.status(app, binding))
}

/// Settings has begun to record a shortcut, or has finished. Until it has --
/// or [`RECORDING`] is over -- a key claimed here only says what it is.
pub fn record(app: &AppHandle, on: bool) {
    let now = Instant::now();
    {
        let hotkeys = app.state::<Hotkeys>();
        let mut inner = hotkeys.inner.lock().expect("hotkeys lock");
        inner.recording = match on {
            true => Some(now + RECORDING),
            false => inner.recording.map(|until| until.min(now + SETTLING)),
        };
    }
    platform::record_fn(app, on);
}

/// Whether Settings is recording a shortcut now.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_recording(app: &AppHandle) -> bool {
    app.state::<Hotkeys>().inner.lock().expect("hotkeys lock").is_recording(Instant::now())
}

/// Tell the page that is recording what was pressed.
fn tell_pressed(app: &AppHandle, accelerator: &str) {
    if let Err(e) = app.emit(PRESSED_EVENT, accelerator) {
        tracing::debug!(error = %e, "a recorded shortcut could not be told");
    }
}

/// A key was pressed, or let go. `token` is the activation token a portal
/// sent with it: proof the person asked, which is what lets a window take
/// focus on Wayland. `stamp` is when a portal says it happened, and `at` when it
/// did by this process's clock.
fn activate(
    app: &AppHandle,
    binding: Binding,
    pressed: bool,
    token: Option<String>,
    stamp: Option<std::time::Duration>,
    at: Instant,
) {
    {
        let hotkeys = app.state::<Hotkeys>();
        let mut inner = hotkeys.inner.lock().expect("hotkeys lock");
        // Being recorded, not used: also one that is switched off, whose key
        // the desktop still has. Fn is told by whoever listens for it then.
        if inner.only_recorded(binding, pressed, Instant::now()) {
            let kept = platform::status(&inner, binding).filter(|s| s.registered || !s.on);
            let key = match kept {
                Some(status) => Some(status.shortcut),
                None => inner.shortcut(binding).filter(|s| !is_fn(s)).map(|s| accelerator(&s)),
            };
            drop(inner);
            if let Some(key) = key.filter(|_| pressed) {
                tell_pressed(app, &key);
            }
            return;
        }
        // Through the portal a key switched off is still bound -- see `apply`
        // -- and its presses and releases are dropped here.
        if !inner.wanted(binding) {
            return;
        }
    }
    // Only the keys that can be held have anything to do when let go.
    if !pressed && !binding.hears_release() {
        return;
    }
    match binding {
        Binding::Palette => {
            raise_main(app, token);
            if let Err(e) = app.emit(PALETTE_EVENT, ()) {
                tracing::debug!(error = %e, "the palette could not be raised");
            }
        }
        Binding::Writing => crate::writing::trigger(app, token),
        Binding::VoiceTyping => crate::voicetyping::key(app, pressed, token, stamp, at),
        Binding::Talk => crate::talk::key(app, pressed, token, stamp, at),
    }
}

/// How long after a press [`take_back`] may still come: a second, and the
/// slack of a busy runtime.
pub const TAKEN_BACK_WITHIN: std::time::Duration = std::time::Duration::from_millis(1_500);

/// The press at `at` was not one after all: it was half of a combination, with
/// Fn. Undo what it began.
// Only a Mac has Fn; compiled everywhere so that it is checked everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn take_back(app: &AppHandle, binding: Binding, at: Instant) {
    match binding {
        // Over and done with at the press, and never Fn's.
        Binding::Palette | Binding::Writing => {}
        Binding::VoiceTyping => crate::voicetyping::take_back(app, at),
        Binding::Talk => crate::talk::take_back(app, at),
    }
}

/// Raise the main window, passing a portal's activation token on so the
/// desktop lets it take focus.
pub(crate) fn raise_main(app: &AppHandle, token: Option<String>) {
    crate::windows::front::bring(app, crate::MAIN_WINDOW, token);
}

/// Decide how keys are claimed on this desktop, and claim the ones wanted at
/// startup: the palette's, and writing help's and voice typing's if they are
/// switched on.
///
/// The portal is looked for only on Wayland. It answers asynchronously -- the
/// first time, only once the person has answered its dialog -- so this
/// returns before anything is claimed; the settings pane reads the outcome
/// when it is drawn.
pub fn install(app: &AppHandle) {
    // Here, on the main thread, whose loop hears the setting change.
    crate::voicetyping::watch_key_repeat();
    let writing = crate::writing::configured_shortcut();
    let voice_typing = crate::voicetyping::configured_shortcut();
    let talk = crate::talk::configured_shortcut();
    if platform::install(app, writing, voice_typing, talk) {
        return;
    }
    let hotkeys = app.state::<Hotkeys>();
    let _ = hotkeys.set_palette(app, true);
    let _ = hotkeys.set_writing(app, writing);
    let _ = hotkeys.set_voice_typing(app, voice_typing);
    let _ = hotkeys.set_talk(app, talk);
}

/// Whether the palette's key is claimed right now -- whether a hidden window
/// has a way back.
pub fn is_registered(app: &AppHandle) -> bool {
    app.state::<Hotkeys>().is_registered(app, Binding::Palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_writing_shortcut_needs_a_modifier_and_must_not_be_the_palettes() {
        let parse = |key| parse_beside(key, default_palette());
        assert!(parse("Ctrl+Alt+Space").is_ok());
        assert!(parse("Super+W").is_ok());
        assert!(parse("W").is_err());
        assert!(parse("Shift+W").is_err(), "Shift alone is how a capital is typed");
        assert!(parse("Ctrl+Shift+W").is_ok());
        assert!(parse("Ctrl+Shift+Space").is_err());
        assert!(parse("Ctrl+Nonsense").is_err());
        // And once the palette's is another, that is the one it may not be.
        let palette = combination("Ctrl+Alt+P").unwrap();
        assert!(parse_beside("Ctrl+Shift+Space", palette).is_ok());
        assert!(parse_beside("ctrl+alt+p", palette).is_err());
    }

    #[test]
    fn the_palettes_key_is_what_was_chosen_and_the_default_until_one_is() {
        assert_eq!(combination(DEFAULT_PALETTE).unwrap(), default_palette());
        assert_eq!(PaletteConfig::default().shortcut, DEFAULT_PALETTE);
        let kept: PaletteConfig = serde_json::from_str(r#"{"shortcut":"Super+K"}"#).unwrap();
        assert_eq!(kept.shortcut, "Super+K");
        assert_eq!(serde_json::from_str::<PaletteConfig>("{}").unwrap().shortcut, DEFAULT_PALETTE);
    }

    #[test]
    fn a_key_is_told_in_the_words_it_can_be_chosen_with() {
        for key in ["Ctrl+Alt+Space", "Alt+Shift+W", "Super+5", "F9", "Ctrl+Super+ArrowUp", "Alt+-"]
        {
            let shortcut = combination(key).unwrap();
            assert_eq!(combination(&accelerator(&shortcut)).unwrap(), shortcut, "{key}");
        }
        assert_eq!(accelerator(&combination("shift+ctrl+m").unwrap()), "Ctrl+Shift+M");
    }

    #[test]
    fn the_palette_cannot_take_a_key_that_is_kept_for_another() {
        let kept = |binding| match binding {
            Binding::Palette => DEFAULT_PALETTE.to_string(),
            Binding::Writing => "Ctrl+Alt+Space".into(),
            Binding::VoiceTyping => "not a key".into(),
            Binding::Talk => "Ctrl+Alt+A".into(),
        };
        let whose = |key| taken_from_palette(combination(key).unwrap(), kept);
        assert_eq!(whose("Ctrl+Alt+Space"), Some(Binding::Writing));
        assert_eq!(whose("alt+ctrl+a"), Some(Binding::Talk));
        assert_eq!(whose("Ctrl+Alt+B"), None);
        assert_eq!(whose(DEFAULT_PALETTE), None, "its own");
    }

    #[test]
    fn a_key_held_since_before_a_recording_is_still_let_go_of() {
        let now = Instant::now();
        let mut inner = Inner { talk: combination("Ctrl+Alt+A").ok(), ..Default::default() };
        assert!(!inner.only_recorded(Binding::Talk, true, now));
        inner.recording = Some(now + RECORDING);
        assert!(!inner.only_recorded(Binding::Talk, false, now), "it opened the microphone");
        assert!(inner.only_recorded(Binding::Talk, true, now));
        assert!(inner.only_recorded(Binding::Talk, false, now), "it opened nothing");
    }

    #[test]
    fn a_recording_ends_by_itself() {
        let now = Instant::now();
        let mut inner = Inner::default();
        assert!(!inner.is_recording(now));
        inner.recording = Some(now + RECORDING);
        assert!(inner.is_recording(now));
        assert!(!inner.is_recording(now + RECORDING));
    }

    #[test]
    fn a_function_key_needs_no_modifier() {
        for key in ["F1", "f9", "Shift+F5", "F24", "Ctrl+F9"] {
            assert!(parse(key).is_ok(), "{key}");
        }
        for key in ["Space", "Home", "Delete", "Shift+Tab", "5"] {
            assert!(parse(key).is_err(), "{key}");
        }
    }

    #[test]
    fn fn_is_a_shortcut_only_where_it_can_be_heard_and_never_part_of_one() {
        for name in ["Fn", " fn ", "Globe"] {
            assert_eq!(parse(name).is_ok(), platform::HEARS_FN, "{name}");
        }
        assert!(parse("Fn+F9").is_err());
        assert!(parse("Ctrl+Fn").is_err());
        let key = Shortcut::new(None, Code::Fn);
        assert!(is_fn(&key));
        assert_eq!(describe(&key), "Fn");
    }

    #[test]
    fn shortcuts_are_written_the_way_people_write_them() {
        // The macOS glyphs are checked by nobody here.
        if platform::JOIN.is_empty() {
            return;
        }
        assert_eq!(describe(&parse("Ctrl+Alt+Space").unwrap()), "Ctrl+Alt+Space");
        assert_eq!(describe(&parse("alt+shift+w").unwrap()), "Alt+Shift+W");
        assert_eq!(describe(&parse("Super+5").unwrap()), "Super+5");
    }

    #[test]
    fn the_default_writing_shortcut_parses() {
        assert!(parse(DEFAULT_WRITING).is_ok());
    }

    #[test]
    fn the_default_talk_shortcut_parses_and_is_nobody_elses() {
        let talk = parse(crate::talk::DEFAULT_SHORTCUT).expect("it parses");
        assert_ne!(talk, parse(DEFAULT_WRITING).unwrap());
        assert_ne!(talk, parse(crate::voicetyping::DEFAULT_SHORTCUT).unwrap());
    }

    #[test]
    fn the_default_voice_typing_shortcut_parses_and_is_not_writing_helps() {
        let voice_typing = parse(crate::voicetyping::DEFAULT_SHORTCUT).expect("it parses");
        assert_ne!(voice_typing, parse(DEFAULT_WRITING).unwrap());
    }
}
