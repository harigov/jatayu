//! Linux: the `GlobalShortcuts` portal, which Wayland needs, and the names
//! keys have on a PC keyboard.

use std::collections::BTreeMap;

use jatayu_service::error::{CommandError, CommandResult};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{ALL, Binding, Hotkeys, Inner, KeyStatus, activate, whose};

/// Whether Fn on its own can be a shortcut. Most keyboards keep
/// it to themselves. Where one does not, X11 has no room for its code, and
/// GNOME 50 cannot write it down: GTK has no name for `XF86Fn`, so its dialog
/// saves the shortcut with no key. A remapper that sends an F-key for it works.
pub const HEARS_FN: bool = false;

pub fn claim_fn(_: &AppHandle, _: Binding) {}

pub fn release_fn(_: &AppHandle) {}

/// Nor can it be recorded.
pub fn record_fn(_: &AppHandle, _: bool) {}

pub fn fn_problem() -> Option<String> {
    Some(super::NO_FN.into())
}

pub const CONTROL: &str = "Ctrl";
pub const ALT: &str = "Alt";
pub const SHIFT: &str = "Shift";
pub const SUPER: &str = "Super";
pub const JOIN: &str = "+";

/// What the portal is doing, kept with the rest of the state.
#[derive(Default)]
pub struct Portal {
    /// This is a Wayland session, so keys are the portal's or nobody's. Set
    /// by `install` before it looks for one, so that nothing is grabbed
    /// through Xwayland meanwhile.
    wayland: bool,
    /// `install` has had its answer about whether there is a portal.
    answered: bool,
    /// Set once `install` has found a GlobalShortcuts portal; every claim
    /// goes through it from then on.
    shortcuts: Option<crate::portal::Shortcuts>,
    /// Whether the portal has been asked for the keys yet. It is asked once
    /// per process, for both -- see `plan`.
    asked: bool,
    /// Whether the desktop is being asked for a different key -- see `choose`.
    choosing: bool,
    /// The keys chosen here that the desktop agreed to.
    choices: Choices,
}

impl Portal {
    /// Whether the portal still has to be asked for the keys: never asked
    /// yet, or asked and refused -- the dialog cancelled, say -- in which
    /// case the next switch in Settings is the person asking again.
    fn needs_asking(&self) -> bool {
        let refused = self.shortcuts.as_ref().is_some_and(|p| matches!(p.bound(), Some(Err(_))));
        !self.choosing && (!self.asked || refused)
    }
}

/// What the desktop's shortcut dialog says `binding` does.
fn description(binding: Binding) -> &'static str {
    match binding {
        Binding::Palette => "Open Jatayu’s command palette",
        Binding::Writing => "Improve, correct or shorten the selected text",
        Binding::VoiceTyping => "Type what you say into the focused text field",
        Binding::Talk => "Talk to Jatayu",
    }
}

pub fn status(inner: &Inner, binding: Binding) -> Option<KeyStatus> {
    if !inner.portal.wayland {
        return None;
    }
    let on = inner.wanted(binding);
    let fallback = inner.described(binding);
    let Some(portal) = inner.portal.shortcuts.as_ref() else {
        let unavailable = inner.portal.answered;
        return Some(KeyStatus {
            on,
            registered: false,
            shortcut: fallback,
            desktop_managed: false,
            asks_desktop: false,
            problem: unavailable
                .then(|| "This desktop doesn’t let apps take a key for themselves.".into()),
            unavailable,
            command: unavailable.then(open_command).flatten(),
        });
    };
    let (registered, shortcut, problem) = match portal.bound() {
        None if on => (false, fallback, Some("waiting for the desktop to confirm the key".into())),
        None => (false, fallback, None),
        Some(Err(e)) => (false, fallback, on.then_some(e)),
        Some(Ok(bound)) => match bound.iter().find(|(id, _)| binding_of(id) == Some(binding)) {
            // Registered only while it is also switched on: a key that
            // is switched off stays bound -- see `plan` -- but does
            // nothing, and nothing should count on it as a way back.
            Some((_, trigger)) if trigger.trim().is_empty() => (
                false,
                "no key".into(),
                on.then(|| "the desktop has this shortcut with no key assigned".into()),
            ),
            Some((_, trigger)) => (on, crate::portal::readable_trigger(trigger), None),
            None => (false, fallback, on.then(|| "the desktop didn’t bind it".into())),
        },
    };
    Some(KeyStatus {
        on,
        registered,
        shortcut,
        desktop_managed: true,
        asks_desktop: asks_desktop(),
        problem,
        unavailable: false,
        command: None,
    })
}

/// What a shortcut runs to open this copy: an AppImage is a file somewhere,
/// with nothing of its name on the `PATH`.
fn open_command() -> Option<String> {
    let program = crate::updates::program_to_start().ok()?;
    Some(as_command(program.to_str()?))
}

/// `path` as one word of a command line.
fn as_command(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    if path.chars().all(plain) { path.into() } else { format!("'{}'", path.replace('\'', r"'\''")) }
}

/// Wait -- briefly -- for the desktop to answer whatever the next `set_*`
/// call asks of it. The portal's side of [`Hotkeys::answer`].
pub fn answer(portal: &Portal) -> impl std::future::Future<Output = ()> + Send + 'static + use<> {
    // Asked already: a switch now only changes what a press does.
    let waiter = if portal.needs_asking() {
        portal.shortcuts.as_ref().map(crate::portal::Shortcuts::next_answer)
    } else {
        None
    };
    async move {
        if let Some(mut waiter) = waiter {
            // Asked again after a refusal, the refusal is taken away first.
            let answered =
                async { while waiter.changed().await.is_ok() && waiter.borrow().is_none() {} };
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), answered).await;
        }
    }
}

/// Whether a key being let go is reported: through the portal where the
/// desktop sends `Deactivated`, and always through the plugin.
pub fn reports_releases(portal: &Portal) -> bool {
    portal.shortcuts.as_ref().is_none_or(crate::portal::Shortcuts::reports_releases)
}

/// Whether keys are claimed through the plugin: never on Wayland.
pub fn through_plugin(portal: &Portal) -> bool {
    !portal.wayland
}

/// On Wayland, ask the portal for the keys if there is one, and say that
/// nothing is left for the plugin to do.
pub fn plan(inner: &mut Inner) -> bool {
    // Through the portal, all four keys are asked for once, whatever is
    // switched on, and switching one off only stops it doing anything.
    //
    // Because the desktop remembers the last set of keys it was asked
    // for and nothing else: binding the palette's alone forgets writing
    // help's and voice typing's -- and whatever key somebody chose for them
    // in the desktop's settings -- and asking for it again brings the desktop's dialog
    // back. A switch in this application should not do either. (Checked
    // against GNOME 50.) Asked again only if the last asking was
    // refused.
    if !inner.portal.wayland {
        return false;
    }
    if inner.portal.needs_asking()
        && let Some(portal) = inner.portal.shortcuts.as_ref()
    {
        portal.want(keys(&inner.portal.choices));
        inner.portal.asked = true;
    }
    true
}

// ---- a different key ---------------------------------------------------------

/// The keys chosen here that the desktop agreed to, by [`Binding::id`].
const FILE: &str = "desktop-keys.json";

type Choices = BTreeMap<String, Choice>;

/// A key chosen in Settings here in place of the one first asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Choice {
    /// How many times a different one has been agreed to: see [`portal_id`].
    times: u32,
    /// The accelerator, as it was typed.
    shortcut: String,
}

/// What the portal files `binding` under: its name, and which choice of key
/// this is.
///
/// A desktop asked again for an id it knows answers with the key it has for
/// it, whatever key is suggested. A different key is therefore a new id, for
/// which it asks the person as it did the first time; and since it remembers
/// only the last set it was asked for, the old id and its key are forgotten.
fn portal_id(binding: Binding, choices: &Choices) -> String {
    match choices.get(binding.id()).map_or(0, |c| c.times) {
        0 => binding.id().into(),
        times => format!("{}.{times}", binding.id()),
    }
}

/// The key a portal's id is for, whichever choice of it.
fn binding_of(id: &str) -> Option<Binding> {
    let name = id.split_once('.').map_or(id, |(name, _)| name);
    ALL.into_iter().find(|b| b.id() == name)
}

/// All four keys, as they are asked of the portal.
fn keys(choices: &Choices) -> Vec<crate::portal::Wanted> {
    ALL.into_iter()
        .map(|binding| {
            let chosen = choices.get(binding.id()).map(|c| c.shortcut.clone());
            let shortcut = chosen.unwrap_or_else(|| super::kept(binding));
            crate::portal::Wanted {
                id: portal_id(binding, choices),
                description: description(binding),
                preferred: super::combination(&shortcut)
                    .ok()
                    .and_then(|s| crate::portal::xdg_trigger(&s)),
            }
        })
        .collect()
}

/// Which of the keys is `trigger`: going by what the desktop has bound, or
/// where it has bound none, by what it will be asked for. It would bind a
/// second one to the same key without a word, and only ever press the first.
fn holder(
    bound: Option<&crate::portal::Bound>,
    asked: &[crate::portal::Wanted],
    trigger: &str,
) -> Option<Binding> {
    match bound {
        Some(bound) => bound
            .iter()
            .filter(|(_, described)| crate::portal::is_trigger(described, trigger))
            .find_map(|(id, _)| binding_of(id)),
        None => asked
            .iter()
            .filter(|key| key.preferred.as_deref() == Some(trigger))
            .find_map(|key| binding_of(&key.id)),
    }
}

/// Whether a different key can be asked for from here.
///
/// GNOME's settings show an application's keys only on its own page, which the
/// hidden entry Jatayu registers with the portals under does not have. Other
/// desktops show them in their settings, or -- Hyprland -- have the person
/// bind the ids themselves, which a new id would break.
fn asks_desktop() -> bool {
    crate::gnome::running()
}

pub async fn choose(app: &AppHandle, binding: Binding, accelerator: &str) -> CommandResult<()> {
    let invalid = |why: String| CommandError::new("invalid", why);
    let shortcut = super::combination(accelerator).map_err(invalid)?;
    let trigger = crate::portal::xdg_trigger(&shortcut).ok_or_else(|| {
        invalid("the desktop can’t use that key; try F1 to F12, or F14 to F18".into())
    })?;
    let hotkeys = app.state::<Hotkeys>();

    let (after, told) = {
        let mut inner = hotkeys.inner.lock().expect("hotkeys lock");
        let Some(portal) = inner.portal.shortcuts.as_ref().filter(|_| asks_desktop()) else {
            return Err(CommandError::new(
                "unsupported",
                "the shortcut is changed in this desktop’s own settings",
            ));
        };
        let bound = match portal.bound() {
            Some(bound) if !inner.portal.choosing => bound.ok(),
            _ => {
                return Err(CommandError::new(
                    "busy",
                    "the desktop is still asking about a shortcut; answer that first",
                ));
            }
        };
        let before = keys(&inner.portal.choices);
        match holder(bound.as_ref(), &before, &trigger) {
            Some(held) if held != binding => {
                return Err(invalid(format!("that is already {} shortcut", whose(held))));
            }
            Some(_) if bound.is_some() => return Ok(()),
            _ => {}
        }
        let mut after = inner.portal.choices.clone();
        let choice = after.entry(binding.id().into()).or_default();
        choice.times += 1;
        choice.shortcut = accelerator.trim().into();
        // Keys the desktop never agreed to would only bring its dialog back.
        let told = portal.change(keys(&after), bound.is_some().then_some(before));
        inner.portal.choosing = true;
        (after, told)
    };
    let answer = told.await;

    let mut inner = hotkeys.inner.lock().expect("hotkeys lock");
    inner.portal.choosing = false;
    match answer {
        Ok(Ok(())) => {
            // Known here whether or not it can be written down: the next
            // choice has to be a new id again.
            inner.portal.choices = after;
            crate::machine_config::save(FILE, &inner.portal.choices).map_err(|e| {
                CommandError::new(
                    "hotkey",
                    format!("the shortcut works, but couldn’t be saved for next time: {e}"),
                )
            })
        }
        Ok(Err(crate::portal::Refused { restored: true })) => Err(CommandError::new(
            "refused",
            "the new shortcut wasn’t confirmed, so nothing has changed",
        )),
        Ok(Err(_)) | Err(_) => Err(CommandError::new(
            "refused",
            "the desktop has none of Jatayu’s shortcuts now; confirm one, or switch one off and on",
        )),
    }
}

/// Raise the main window, passing a portal's activation token on so the
/// desktop lets it take focus.
pub fn raise_main(app: &AppHandle, token: Option<String>) {
    if let Some(token) = token
        && let Some(window) = app.get_webview_window(crate::MAIN_WINDOW)
    {
        let _ = app.run_on_main_thread(move || {
            use gtk::prelude::GtkWindowExt;
            if let Ok(gtk_window) = window.gtk_window() {
                gtk_window.set_startup_id(&token);
            }
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        });
        return;
    }
    crate::tray::raise_window(app);
}

/// On Wayland, claim the keys through the portal; true when that is
/// under way, and nothing is left to do here.
pub fn install(
    app: &AppHandle,
    writing: Option<tauri_plugin_global_shortcut::Shortcut>,
    voice_typing: Option<tauri_plugin_global_shortcut::Shortcut>,
    talk: Option<tauri_plugin_global_shortcut::Shortcut>,
) -> bool {
    if !crate::writing::wayland_session(app) {
        return false;
    }
    app.state::<Hotkeys>().inner.lock().expect("hotkeys lock").portal.wayland = true;
    let handle = app.clone();
    // Read here, on the main thread, where `setup` runs.
    let parent =
        app.get_webview_window(crate::MAIN_WINDOW).and_then(|w| crate::portal::parent_of(&w));
    tauri::async_runtime::spawn(async move {
        // The export's future holds the raw surface across its awaits,
        // so it is run to completion on a thread of its own.
        let parent = match parent {
            Some(p) => tauri::async_runtime::spawn_blocking(move || {
                tauri::async_runtime::block_on(p.export())
            })
            .await
            .ok()
            .flatten(),
            None => None,
        };
        let on_activate = {
            let handle = handle.clone();
            move |id: &str, pressed: bool, token: Option<String>, stamp| {
                let Some(binding) = binding_of(id) else { return };
                activate(&handle, binding, pressed, token, Some(stamp), std::time::Instant::now());
            }
        };
        let portal = crate::portal::Shortcuts::connect(parent, on_activate).await;
        let hotkeys = handle.state::<Hotkeys>();
        {
            let mut inner = hotkeys.inner.lock().expect("hotkeys lock");
            inner.portal.shortcuts = portal;
            inner.portal.answered = true;
            // The ids of a choice made on GNOME are not another desktop's.
            if asks_desktop() {
                inner.portal.choices = crate::machine_config::load(FILE);
            }
        }
        let _ = hotkeys.set_palette(&handle, true);
        // Through the portal the line above asked for every key, and
        // these only record which of the others are on. Without a portal --
        // a compositor with no GlobalShortcuts -- nothing is claimed.
        let _ = hotkeys.set_writing(&handle, writing);
        let _ = hotkeys.set_voice_typing(&handle, voice_typing);
        let _ = hotkeys.set_talk(&handle, talk);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_different_key_is_a_new_id_and_still_the_same_binding() {
        let mut choices = Choices::default();
        assert_eq!(portal_id(Binding::VoiceTyping, &choices), "voice-typing");
        choices.insert("voice-typing".into(), Choice { times: 2, shortcut: "F16".into() });
        let keys = keys(&choices);
        let ids: Vec<&str> = keys.iter().map(|k| k.id.as_str()).collect();
        assert_eq!(ids, ["palette", "writing", "voice-typing.2", "talk"]);
        assert_eq!(keys[0].preferred.as_deref(), Some("CTRL+SHIFT+space"));
        assert_eq!(keys[2].preferred.as_deref(), Some("XF86Launch7"));
        for (key, binding) in keys.iter().zip(ALL) {
            assert_eq!(binding_of(&key.id), Some(binding));
        }
        assert_eq!(binding_of("voice"), None);
    }

    #[test]
    fn a_key_another_action_has_is_found_by_what_the_desktop_says_it_is() {
        let bound = vec![
            ("palette".into(), "Press <Control><Alt>space".into()),
            ("voice-typing.1".into(), "Press Launch7".into()),
            ("talk".into(), String::new()),
        ];
        let asked = keys(&Choices::default());
        let holder = |bound, trigger| holder(bound, &asked, trigger);
        assert_eq!(holder(Some(&bound), "CTRL+ALT+space"), Some(Binding::Palette));
        assert_eq!(holder(Some(&bound), "XF86Launch7"), Some(Binding::VoiceTyping));
        assert_eq!(holder(Some(&bound), "CTRL+SHIFT+space"), None);
        // Refused them all: two of the same must not be asked for either.
        assert_eq!(holder(None, "CTRL+SHIFT+space"), Some(Binding::Palette));
    }

    #[test]
    fn a_wayland_desktop_with_no_portal_takes_no_key() {
        let mut inner = Inner {
            palette: true,
            portal: Portal { wayland: true, ..Portal::default() },
            ..Inner::default()
        };
        assert!(!through_plugin(&inner.portal));
        assert!(plan(&mut inner), "nothing is left for the plugin");
        let waiting = status(&inner, Binding::Palette).unwrap();
        assert!(!waiting.registered && !waiting.unavailable && waiting.problem.is_none());

        inner.portal.answered = true;
        let refused = status(&inner, Binding::Palette).unwrap();
        assert!(!refused.registered && refused.unavailable && refused.problem.is_some());

        inner.portal = Portal::default();
        assert!(through_plugin(&inner.portal) && !plan(&mut inner));
        assert!(status(&inner, Binding::Palette).is_none());
    }

    #[test]
    fn a_path_is_one_word_of_a_command() {
        assert_eq!(as_command("/usr/bin/jatayu-app"), "/usr/bin/jatayu-app");
        assert_eq!(as_command("/home/me/My Apps/J.AppImage"), "'/home/me/My Apps/J.AppImage'");
        assert_eq!(as_command("/home/o'n/J"), r"'/home/o'\''n/J'");
    }

    #[test]
    fn choices_are_read_back_as_written() {
        let choices: Choices =
            [("talk".to_string(), Choice { times: 1, shortcut: "F9".into() })].into();
        let written = serde_json::to_string(&choices).unwrap();
        assert_eq!(written, r#"{"talk":{"times":1,"shortcut":"F9"}}"#);
        assert_eq!(serde_json::from_str::<Choices>(&written).unwrap(), choices);
    }
}
