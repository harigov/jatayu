//! The names a dock may know this app by.

/// The desktop file ids this process might be known to a dock by. All of
/// them are told: a dock ignores an id it has no icon for.
///
/// There are three ways Jatayu gets onto a desktop, and each names its
/// desktop file differently: whatever launched it, if the launcher said so
/// (`GIO_LAUNCHED_DESKTOP_FILE`, which GLib sets for anything started through
/// a `GDesktopAppInfo` -- GNOME Shell's launchers among them); the `.deb`,
/// whose file `tauri-bundler` names after the product (`Jatayu.desktop`);
/// and `make desktop-entry`, which names it after the binary
/// (`jatayu-app.desktop`) for a build run from the checkout.
///
/// Tauri's own `set_badge_count` names only the second, which is one reason
/// this sends the signal itself. The other is that Tauri sends it through
/// libunity, loaded at run time, which few distributions besides Ubuntu
/// install. The signal needs neither: it is one D-Bus message.
pub(super) fn desktop_ids(launched: Option<&str>, product: &str, binary: &str) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(name) =
        launched.and_then(|path| std::path::Path::new(path).file_name()).and_then(|n| n.to_str())
        && name.ends_with(".desktop")
    {
        ids.push(name.to_string());
    }
    for id in [format!("{product}.desktop"), format!("{binary}.desktop")] {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_installed_names_are_told_when_the_launcher_said_nothing() {
        assert_eq!(
            desktop_ids(None, "Jatayu", "jatayu-app"),
            ["Jatayu.desktop", "jatayu-app.desktop"],
        );
    }

    #[test]
    fn the_launching_desktop_file_comes_first_and_is_not_repeated() {
        assert_eq!(
            desktop_ids(Some("/usr/share/applications/Jatayu.desktop"), "Jatayu", "jatayu-app"),
            ["Jatayu.desktop", "jatayu-app.desktop"],
        );
        assert_eq!(
            desktop_ids(
                Some("/home/sam/.local/share/applications/my-jatayu.desktop"),
                "Jatayu",
                "jatayu-app"
            ),
            ["my-jatayu.desktop", "Jatayu.desktop", "jatayu-app.desktop"],
        );
    }

    #[test]
    fn a_launch_path_that_is_not_a_desktop_file_is_ignored() {
        assert_eq!(
            desktop_ids(Some("/usr/bin/jatayu-app"), "Jatayu", "jatayu-app"),
            ["Jatayu.desktop", "jatayu-app.desktop"],
        );
    }
}
