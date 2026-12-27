//! What each system reads, written and read back. Apart from the systems'
//! own files so that all of it is tested everywhere.

// Each build uses only its own system's share.
#![cfg_attr(not(test), allow(dead_code))]

use super::LoginItem;

/// A desktop entry for `~/.config/autostart`.
pub(super) fn desktop_entry(item: &LoginItem) -> String {
    let program = item.program.to_string_lossy();
    let exec = std::iter::once(&*program)
        .chain(item.args.iter().copied())
        .map(exec_word)
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={exec}\nTryExec={}\n\
         X-GNOME-Autostart-enabled=true\n",
        item.name,
        program.replace('\\', "\\\\"),
    )
}

/// One argument of an `Exec` line: quoted, with the quoting rule's escapes
/// written again for the file's own rule for strings, and `%` doubled.
fn exec_word(word: &str) -> String {
    let mut out = String::from("\"");
    for c in word.chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether a desktop entry is one the session will start.
pub(super) fn entry_is_on(entry: &str) -> bool {
    !entry
        .lines()
        .map(str::trim)
        .any(|line| line == "Hidden=true" || line == "X-GNOME-Autostart-enabled=false")
}

pub(super) fn entry_program(entry: &str) -> Option<String> {
    let value = entry.lines().find_map(|line| line.strip_prefix("TryExec="))?;
    Some(value.replace("\\\\", "\\"))
}

/// A launch agent for `~/Library/LaunchAgents`.
pub(super) fn plist(item: &LoginItem) -> String {
    let program = item.program.to_string_lossy();
    let words: String = std::iter::once(&*program)
        .chain(item.args.iter().copied())
        .map(|word| format!("        <string>{}</string>\n", xml(word)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n    \
         <key>Label</key>\n    <string>{}</string>\n    \
         <key>ProgramArguments</key>\n    <array>\n{words}    </array>\n    \
         <key>RunAtLoad</key>\n    <true/>\n    \
         <key>LimitLoadToSessionType</key>\n    <string>Aqua</string>\n    \
         <key>ProcessType</key>\n    <string>Interactive</string>\n\
         </dict>\n</plist>\n",
        xml(item.id)
    )
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub(super) fn plist_program(plist: &str) -> Option<String> {
    let (_, after) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, after) = after.split_once("<string>")?;
    let (program, _) = after.split_once("</string>")?;
    Some(program.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

/// A Windows command line: the program quoted, since a path may hold spaces.
pub(super) fn command_line(item: &LoginItem) -> String {
    let mut line = format!("\"{}\"", item.program.to_string_lossy());
    for arg in item.args {
        line.push(' ');
        line.push_str(arg);
    }
    line
}

pub(super) fn command_program(line: &str) -> Option<String> {
    match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map(|(program, _)| program.to_string()),
        None => line.split_whitespace().next().map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn item(program: &str) -> LoginItem<'_> {
        LoginItem {
            id: "app.jatayu.Jatayu",
            name: "Jatayu",
            program: Path::new(program),
            args: &["--hidden"],
        }
    }

    #[test]
    fn a_desktop_entry_quotes_what_exec_would_read_otherwise() {
        let entry = desktop_entry(&item("/home/a b/50% $HOME/jatayu"));
        assert!(entry.contains(r#"Exec="/home/a b/50%% \\$HOME/jatayu" "--hidden""#), "{entry}");
        assert_eq!(entry_program(&entry).as_deref(), Some("/home/a b/50% $HOME/jatayu"));
        assert!(entry_is_on(&entry));
        assert!(!entry_is_on(&format!("{entry}Hidden=true\n")));
        assert!(!entry_is_on("X-GNOME-Autostart-enabled=false\n"));
    }

    #[test]
    fn a_launch_agent_escapes_its_words() {
        let written = plist(&item("/Apps/A & <B>/jatayu"));
        assert!(written.contains("<string>/Apps/A &amp; &lt;B&gt;/jatayu</string>"), "{written}");
        assert!(written.contains("<string>--hidden</string>"));
        assert_eq!(plist_program(&written).as_deref(), Some("/Apps/A & <B>/jatayu"));
    }

    #[test]
    fn a_command_line_quotes_the_program() {
        let line = command_line(&item(r"C:\Program Files\Jatayu\jatayu-app.exe"));
        assert_eq!(line, r#""C:\Program Files\Jatayu\jatayu-app.exe" --hidden"#);
        assert_eq!(
            command_program(&line).as_deref(),
            Some(r"C:\Program Files\Jatayu\jatayu-app.exe")
        );
    }
}
