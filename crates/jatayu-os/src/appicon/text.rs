//! What each system reads, written and read back. Apart from the systems'
//! own files so that all of it is tested everywhere.

// Each build uses only its own system's share.
#![cfg_attr(not(test), allow(dead_code))]

use std::path::Path;

use super::AppIcon;

/// The line that marks an entry as an app's icon, and ours.
pub(super) const APP_KEY: &str = "X-Jatayu-App=";

/// The line that marks the program's own hidden entry as written by us.
pub(super) const STAND_IN: &str = "X-Jatayu-Stand-In=true";

/// The desktop entry for one app, whose picture is at `icon`.
pub(super) fn app_entry(item: &AppIcon, icon: &Path) -> String {
    let keywords: String =
        item.keywords.iter().map(|word| value(word).replace(';', "\\;") + ";").collect();
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nGenericName={}\nComment={}\n\
         Keywords={keywords}\nExec={}\nTryExec={}\nIcon={}\nStartupWMClass={}\n\
         StartupNotify=true\nTerminal=false\nCategories=Office;\n{APP_KEY}{}\n",
        value(item.name),
        value(item.generic_name),
        value(item.comment),
        exec(item.program, item.args),
        value(&item.program.to_string_lossy()),
        value(&icon.to_string_lossy()),
        value(item.id),
        value(item.section),
    )
}

/// A hidden entry under the program's own id. The desktop's portals ask for
/// one once a window of the program goes by another id, and not every package
/// installs it.
pub(super) fn stand_in(program: &Path) -> String {
    // `jatayu-app` is the name the packages install their icon under.
    format!(
        "[Desktop Entry]\nType=Application\nName=Jatayu\nExec={}\nTryExec={}\n\
         Icon=jatayu-app\nNoDisplay=true\nTerminal=false\n{STAND_IN}\n",
        exec(program, &[]),
        value(&program.to_string_lossy()),
    )
}

/// A value of the file's own kind of string.
fn value(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n")
}

fn exec(program: &Path, args: &[&str]) -> String {
    let program = program.to_string_lossy();
    std::iter::once(&*program)
        .chain(args.iter().copied())
        .map(exec_word)
        .collect::<Vec<_>>()
        .join(" ")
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

/// The program an entry names.
pub(super) fn entry_program(entry: &str) -> Option<String> {
    let value = entry.lines().find_map(|line| line.strip_prefix("TryExec="))?;
    Some(value.replace("\\\\", "\\"))
}

pub(super) fn is_app_entry(entry: &str) -> bool {
    entry.lines().any(|line| line.starts_with(APP_KEY))
}

pub(super) fn is_stand_in(entry: &str) -> bool {
    entry.lines().any(|line| line == STAND_IN)
}

/// A shortcut's arguments, as one Windows command line.
pub(super) fn arguments(args: &[&str]) -> String {
    args.iter()
        .map(|arg| if arg.contains(' ') { format!("\"{arg}\"") } else { (*arg).to_string() })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(program: &str) -> AppIcon<'_> {
        AppIcon {
            id: "app.jatayu.Jatayu.todo",
            owner: "app.jatayu.Jatayu",
            section: "todo",
            name: "Jatayu Tasks",
            generic_name: "Tasks",
            comment: "What to do next.",
            keywords: &["Tasks", "a;b"],
            program: Path::new(program),
            args: &["--app", "todo"],
            icon: b"<svg/>",
        }
    }

    #[test]
    fn an_app_entry_quotes_what_exec_would_read_otherwise() {
        let entry = app_entry(&item("/home/a b/50% $HOME/jatayu"), Path::new("/i/todo.svg"));
        assert!(
            entry.contains(r#"Exec="/home/a b/50%% \\$HOME/jatayu" "--app" "todo""#),
            "{entry}"
        );
        assert!(entry.contains("\nKeywords=Tasks;a\\;b;\n"), "{entry}");
        assert!(entry.contains("\nStartupWMClass=app.jatayu.Jatayu.todo\n"), "{entry}");
        assert_eq!(entry_program(&entry).as_deref(), Some("/home/a b/50% $HOME/jatayu"));
        assert!(is_app_entry(&entry));
        assert!(!is_stand_in(&entry));
    }

    #[test]
    fn a_stand_in_is_hidden_and_marked() {
        let entry = stand_in(Path::new(r"/odd\place/jatayu"));
        assert!(entry.contains("\nNoDisplay=true\n"));
        assert!(is_stand_in(&entry));
        assert!(!is_app_entry(&entry));
        assert_eq!(entry_program(&entry).as_deref(), Some(r"/odd\place/jatayu"));
    }

    #[test]
    fn arguments_are_quoted_only_where_they_must_be() {
        assert_eq!(arguments(&["--app", "todo"]), "--app todo");
        assert_eq!(arguments(&["a b"]), "\"a b\"");
    }
}
