//! What a keyboard shortcut is, and which are never pressed to go somewhere.
//!
//! A shortcut comes from a page about the application, from its own list of
//! them, or from the person. Whoever named it, one that could send, close,
//! delete or run something is refused here, before anybody is asked about it.

/// The keys there are besides single characters, as a shortcut and a step of
/// using the computer spell them. `cmd` is the Command key on a Mac and the
/// Super or Windows key elsewhere.
pub const KEY_NAMES: &[&str] = &[
    "ctrl",
    "shift",
    "alt",
    "cmd",
    "enter",
    "tab",
    "escape",
    "space",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
];

/// `key` as it is spelled here -- one of [`KEY_NAMES`], or a single
/// character -- however a model wrote it. `None` for a key there is none of.
pub fn key_name(key: &str) -> Option<String> {
    if key == " " {
        return Some("space".into());
    }
    let key = key.trim();
    let mut chars = key.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return (!only.is_control()).then(|| only.to_lowercase().to_string());
    }
    let flat: String =
        key.to_lowercase().chars().filter(|c| !matches!(c, ' ' | '_' | '-')).collect();
    let named = match flat.as_str() {
        "control" | "ctl" => "ctrl",
        "option" | "opt" => "alt",
        "command" | "super" | "meta" | "win" | "windows" => "cmd",
        "return" => "enter",
        "esc" => "escape",
        "spacebar" => "space",
        "del" => "delete",
        "pgup" => "pageup",
        "pgdn" | "pgdown" => "pagedown",
        "arrowup" | "uparrow" => "up",
        "arrowdown" | "downarrow" => "down",
        "arrowleft" | "leftarrow" => "left",
        "arrowright" | "rightarrow" => "right",
        other => other,
    };
    KEY_NAMES.iter().find(|k| **k == named).map(|k| (*k).to_string())
}

/// A shortcut as a page writes it -- "Ctrl+Shift+K", "\u{2318}K", "Alt + \u{2193}" -- as the
/// keys to press together. `None` when it is not one: two in a row, a range,
/// a key there is none of.
pub fn shortcut(text: &str) -> Option<Vec<String>> {
    let mut spaced = String::new();
    for c in text.trim().chars() {
        match c {
            '\u{2318}' => spaced.push_str("cmd+"),
            '\u{2303}' => spaced.push_str("ctrl+"),
            '\u{2325}' => spaced.push_str("alt+"),
            '\u{21e7}' => spaced.push_str("shift+"),
            '\u{2191}' => spaced.push_str("up"),
            '\u{2193}' => spaced.push_str("down"),
            '\u{2190}' => spaced.push_str("left"),
            '\u{2192}' => spaced.push_str("right"),
            c => spaced.push(c),
        }
    }
    // A plus can be the key itself, at the end: "Ctrl++".
    let (spaced, plus) = match spaced.strip_suffix("++") {
        Some(rest) => (rest.to_string(), true),
        None => (spaced, false),
    };
    let apart = if spaced.contains('+') { '+' } else { '-' };
    let mut keys: Vec<String> = spaced.split(apart).map(key_name).collect::<Option<_>>()?;
    if plus {
        keys.push("+".into());
    }
    // Held keys first, in one order, so that two ways to write it are one.
    let rank = |k: &str| HELD.iter().position(|h| *h == k).unwrap_or(HELD.len());
    keys.sort_by_key(|k| rank(k));
    keys.dedup();
    let pressed = keys.iter().filter(|k| !HELD.contains(&k.as_str())).count();
    (pressed == 1 && keys.len() <= 4).then_some(keys)
}

/// The keys that do something only while they are held.
const HELD: &[&str] = &["ctrl", "cmd", "alt", "shift"];

/// Whether `keys` may be pressed to go somewhere, as far as the keys
/// themselves say. Not those that enter, delete, close or quit in most
/// applications or belong to the desktop, and not a bare letter: with the
/// keyboard in a field nobody knew of, that would be typed. `mac` is whether
/// they are for a Mac, where Cmd is the applications' and not the desktop's.
pub fn may_go(keys: &[String], mac: bool) -> bool {
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let Some((last, held)) = keys.split_last() else { return false };
    let holds = |k: &str| held.contains(&k);
    let function = last.len() > 1 && last.starts_with('f') && *last != "f4";
    if !(function || holds("ctrl") || holds("cmd") || holds("alt")) {
        return false;
    }
    if matches!(*last, "enter" | "delete" | "backspace" | "escape" | "space") {
        return false;
    }
    if !mac && (holds("cmd") || (holds("alt") && (holds("ctrl") || function))) {
        return false;
    }
    match *last {
        // Close, quit, undo, paste, cut and copy, which in a terminal ends
        // what is running; and the same with Shift.
        "w" | "q" | "z" | "v" | "x" | "c" => false,
        // Save, new, and the end of what a terminal is running.
        "s" | "n" | "d" => holds("alt") || holds("shift"),
        // The desktop's own, which change the window under everything.
        "tab" => !(holds("alt") || holds("cmd")),
        "f4" => false,
        _ => true,
    }
}

/// Words in what a shortcut is said to do that mean it does more than go
/// somewhere.
const DOES_MORE: &[&str] = &[
    "send", "submit", "post", "close", "quit", "exit", "delete", "remove", "clear", "archive",
    "run", "execute", "stop", "kill", "new", "create", "add", "mute", "leave", "call", "join",
    "sign", "log", "lock", "save", "print", "paste", "cut", "undo", "redo", "rename", "edit",
    "reply", "forward", "discard", "reset", "reload", "restart", "install", "accept",
];

/// Whether what a page says a shortcut does is more than going somewhere.
pub fn does_more(said: &str) -> bool {
    super::names::plain(said)
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| DOES_MORE.contains(&word))
}

/// `keys` as they are written for somebody: "Ctrl+Shift+K".
pub fn written(keys: &[String]) -> String {
    let one = |key: &String| {
        let mut letters = key.chars();
        match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect::<String>(),
            None => String::new(),
        }
    };
    keys.iter().map(one).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Vec<String> {
        shortcut(text).unwrap_or_else(|| panic!("{text:?} is a shortcut"))
    }

    #[test]
    fn a_key_is_read_however_it_was_written() {
        assert_eq!(key_name("Ctrl").as_deref(), Some("ctrl"));
        assert_eq!(key_name("Page_Down").as_deref(), Some("pagedown"));
        assert_eq!(key_name("ArrowUp").as_deref(), Some("up"));
        assert_eq!(key_name("T").as_deref(), Some("t"));
        assert_eq!(key_name(" ").as_deref(), Some("space"));
        assert_eq!(key_name("hyper"), None);
        assert_eq!(key_name(""), None);
    }

    #[test]
    fn a_shortcut_is_read_as_pages_write_it() {
        assert_eq!(keys("Ctrl+K"), ["ctrl", "k"]);
        assert_eq!(keys("Shift + Ctrl + Tab"), ["ctrl", "shift", "tab"]);
        assert_eq!(keys("\u{2318}K"), ["cmd", "k"]);
        assert_eq!(keys("\u{2325}\u{21e7}\u{2193}"), ["alt", "shift", "down"]);
        assert_eq!(keys("Cmd-Shift-J"), ["cmd", "shift", "j"]);
        assert_eq!(keys("Ctrl++"), ["ctrl", "+"]);
        assert_eq!(shortcut("Ctrl+K Ctrl+S"), None, "two in a row");
        assert_eq!(shortcut("Ctrl+1 to 9"), None);
        assert_eq!(shortcut("Ctrl+Shift"), None, "nothing is pressed");
        assert_eq!(shortcut(""), None);
        assert_eq!(written(&keys("ctrl+shift+k")), "Ctrl+Shift+K");
    }

    #[test]
    fn only_a_shortcut_that_goes_somewhere_is_ever_pressed() {
        for good in ["Ctrl+K", "Ctrl+Tab", "Alt+Down", "Ctrl+Shift+A", "F6", "Ctrl+P"] {
            assert!(may_go(&keys(good), false), "{good}");
            assert!(may_go(&keys(good), true), "{good}");
        }
        for on_a_mac in ["Cmd+K", "Cmd+T", "Cmd+Alt+Down", "Cmd+Shift+["] {
            assert!(may_go(&keys(on_a_mac), true), "{on_a_mac}");
            assert!(!may_go(&keys(on_a_mac), false), "{on_a_mac} is the desktop's elsewhere");
        }
        assert!(!may_go(&keys("Ctrl+Alt+T"), false));
        for bad in [
            "Enter",
            "Ctrl+Enter",
            "Delete",
            "Ctrl+Backspace",
            "Ctrl+W",
            "Ctrl+Shift+W",
            "Cmd+Q",
            "Alt+F4",
            "Ctrl+V",
            "Ctrl+Shift+V",
            "Alt+Tab",
            "Cmd+Tab",
            "K",
            "Shift+K",
            "Ctrl+S",
            "Ctrl+N",
            "Ctrl+D",
            "Ctrl+C",
        ] {
            assert!(!may_go(&keys(bad), true) && !may_go(&keys(bad), false), "{bad}");
        }
    }

    #[test]
    fn what_a_page_says_it_does_is_read_too() {
        assert!(does_more("Close tab"));
        assert!(does_more("Start a new message"));
        assert!(does_more("Send message"));
        assert!(!does_more("Go to the next unread channel"));
        assert!(!does_more("Open the quick switcher"));
        assert!(!does_more("Toggle command center"));
    }
}
