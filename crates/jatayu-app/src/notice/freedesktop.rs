//! What the freedesktop notification service asks and reads, apart from the
//! connection to it: pure, and tested on every system.

/// How loudly a notification asks to be noticed, as the freedesktop
/// `urgency` and `sound-name` hints say it.
///
/// The three levels of urgency are 0 low, 1 normal and 2 critical. A server
/// treats critical as "keep this until somebody dismisses it", and GNOME
/// Shell shows it through Do Not Disturb -- which is the whole point of a
/// timer, and why nothing else here uses it. `sound-name` is a name in the
/// sound theme; GNOME Shell plays the sound of a notification that carries
/// one, and a server that does not simply ignores the hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Alert {
    pub(super) urgency: u8,
    pub(super) sound: Option<&'static str>,
}

impl Alert {
    /// What every notification but an alarm asks for. Normal, not critical,
    /// which some shells refuse to time out, and not low, which some never
    /// show.
    const NORMAL: Alert = Alert { urgency: 1, sound: None };

    /// A timer's: critical, with the sound theme's alarm.
    const ALARM: Alert = Alert { urgency: 2, sound: Some("alarm-clock-elapsed") };

    pub(super) fn new(alarm: bool) -> Alert {
        if alarm { Alert::ALARM } else { Alert::NORMAL }
    }
}

/// `org.freedesktop.Notifications` `Notify`'s flat action list: key, label,
/// key, label ..., then the `"default"` action with no label, which is how a
/// daemon is told to report a click on the notification's body -- most
/// draw no button for an action with an empty label, and the rest draw one
/// that does what the body click does.
pub(super) fn flatten_actions(actions: &[(String, String)]) -> Vec<&str> {
    let mut flat: Vec<&str> = Vec::with_capacity(actions.len() * 2 + 2);
    for (key, label) in actions {
        flat.push(key);
        flat.push(label);
    }
    flat.push("default");
    flat.push("");
    flat
}

/// The name of the desktop file that started Jatayu, from what
/// `GIO_LAUNCHED_DESKTOP_FILE` says (GLib sets it for anything started through
/// a `GDesktopAppInfo`, GNOME Shell's launchers among them). One of our apps'
/// own is passed over: to notifications, portals and the badge the process is
/// one thing, whichever icon started it.
pub(crate) fn launched_by(launched: Option<&str>) -> Option<&str> {
    let name = std::path::Path::new(launched?).file_name()?.to_str()?;
    (name.ends_with(".desktop") && !is_an_apps(name)).then_some(name)
}

/// Whether the desktop file `name` is one of our apps' own. Jatayu's own
/// `app.jatayu.Jatayu.desktop` is not.
fn is_an_apps(name: &str) -> bool {
    let id = name.strip_suffix(".desktop").unwrap_or(name);
    id.starts_with(crate::windows::identity::PREFIX)
}

/// Jatayu's own desktop files, in the order they are looked for: the
/// packages', `make desktop-entry`'s, and the hidden one written with the
/// first app's icon.
const OWN_ENTRIES: [&str; 3] =
    ["Jatayu.desktop", "jatayu-app.desktop", "app.jatayu.Jatayu.desktop"];

/// The first of [`OWN_ENTRIES`] in any of the data folders `dirs`.
pub(super) fn installed_entry(
    dirs: &[std::path::PathBuf],
    exists: impl Fn(&std::path::Path) -> bool,
) -> Option<&'static str> {
    OWN_ENTRIES
        .into_iter()
        .find(|name| dirs.iter().any(|dir| exists(&dir.join("applications").join(name))))
}

/// The desktop file's name, minus `.desktop`, a notification's
/// `desktop-entry` hint wants: so the shell groups it under Jatayu and
/// shows its icon. Whatever launched this process ([`launched_by`]); else one
/// of Jatayu's that is installed ([`installed_entry`]); else the binary's
/// name. See `badge::launcher::desktop_ids`, which tells a dock about all the
/// names this process might be known by -- a notification can only name one.
pub(super) fn desktop_entry_name(
    launched: Option<&str>,
    installed: Option<&str>,
    binary: &str,
) -> String {
    launched
        .or(installed)
        .and_then(|name| name.strip_suffix(".desktop"))
        .filter(|stem| !stem.is_empty())
        .unwrap_or(binary)
        .to_string()
}

/// `text` made safe for a notification server that reads markup.
///
/// The freedesktop specification lets a server render a small HTML subset in
/// a notification's body (`<b>`, `<a href>`, `<img src>`) -- KDE shows a
/// linked picture from a local path. What goes in a notification is often
/// somebody else's words: a mail's first lines, an invitation's place, a
/// feed item. Escaped, `<img src="file:///...">` is a line of text, which is
/// all it ever was meant to be. Only the body: the summary is plain text to
/// GNOME and KDE, which would show the escapes themselves.
pub(super) fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_text_cannot_carry_markup() {
        assert_eq!(
            escape_markup(r#"<img src="file:///etc/passwd"> & <a href="x">pay</a>"#),
            "&lt;img src=\"file:///etc/passwd\"&gt; &amp; &lt;a href=\"x\"&gt;pay&lt;/a&gt;"
        );
        assert_eq!(
            escape_markup("Lunch at 12:30 \u{2014} caf\u{e9}"),
            "Lunch at 12:30 \u{2014} caf\u{e9}"
        );
        // The ampersand first, or the others would be escaped twice.
        assert_eq!(escape_markup("&lt;"), "&amp;lt;");
    }

    /// A notification that is not an alarm asks for nothing it did not
    /// before; an alarm is critical and has the alarm sound.
    #[test]
    fn only_an_alarm_is_critical_and_has_a_sound() {
        assert_eq!(Alert::new(false), Alert { urgency: 1, sound: None });
        assert_eq!(Alert::new(true), Alert { urgency: 2, sound: Some("alarm-clock-elapsed") });
    }

    #[test]
    fn the_default_action_is_always_last() {
        let actions = vec![("take".to_string(), "Take notes".to_string())];
        assert_eq!(flatten_actions(&actions), ["take", "Take notes", "default", ""]);
        assert_eq!(flatten_actions(&[]), ["default", ""]);
    }

    #[test]
    fn the_launching_desktop_file_names_the_entry() {
        let launched = launched_by(Some("/home/sam/.local/share/applications/my-jatayu.desktop"));
        assert_eq!(desktop_entry_name(launched, Some("Jatayu.desktop"), "jatayu-app"), "my-jatayu");
        assert_eq!(desktop_entry_name(None, Some("Jatayu.desktop"), "jatayu-app"), "Jatayu");
        assert_eq!(desktop_entry_name(None, None, "jatayu-app"), "jatayu-app");
        assert_eq!(launched_by(Some("/usr/bin/jatayu-app")), None);
        assert_eq!(launched_by(None), None);
    }

    #[test]
    fn an_apps_own_icon_does_not_name_the_process() {
        let todo = "/home/sam/.local/share/applications/app.jatayu.Jatayu.todo.desktop";
        assert_eq!(launched_by(Some(todo)), None);
        assert!(!is_an_apps("org.gnome.Nautilus.desktop"));
        assert_eq!(
            launched_by(Some("/x/app.jatayu.Jatayu.desktop")),
            Some("app.jatayu.Jatayu.desktop"),
            "Jatayu’s own is not an app’s"
        );
    }

    #[test]
    fn the_first_of_our_desktop_files_installed_is_used() {
        let dirs = [std::path::PathBuf::from("/a"), std::path::PathBuf::from("/b")];
        let has = |there: &'static [&str]| {
            installed_entry(&dirs, |path| there.iter().any(|t| path == std::path::Path::new(t)))
        };
        assert_eq!(has(&[]), None);
        assert_eq!(
            has(&[
                "/a/applications/app.jatayu.Jatayu.desktop",
                "/b/applications/jatayu-app.desktop",
            ]),
            Some("jatayu-app.desktop")
        );
        assert_eq!(has(&["/b/applications/Jatayu.desktop"]), Some("Jatayu.desktop"));
    }
}
