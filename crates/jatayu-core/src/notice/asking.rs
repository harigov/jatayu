//! What a question is headed, wherever it is put: the card on the computer,
//! the notification on a phone, the row in Settings → Activity.
//!
//! One place, because the phone's used to be headed "Jatayu" and nothing
//! else -- on a lock screen, that a thing called Jatayu wanted something.

use crate::agent::ASSISTANT_NAME;

/// A yes-or-no question's title, from its kind
/// (`AgentEvent::ConfirmationRequired`'s `kind`): what saying yes does, as a
/// question. Says nothing of what it is about, so it may go on a lock screen.
pub fn ask_title(kind: &str) -> &'static str {
    match kind {
        "destructive" => "Delete this?",
        "outward" => "Send this?",
        "search" => "Look this up?",
        "fetch" => "Open this page?",
        "own_browser" => "Read this in your browser?",
        "type" | "desktop" => "Type this?",
        "copy" => "Copy this?",
        "keep" | "routine" => "Save this?",
        "rewrite" => "Change these?",
        "mail" => "Change your mail?",
        "click" => "Click this?",
        "relay" => "Pass this on?",
        "control" => "Use your mouse and keyboard?",
        "place" => "Go there?",
        "place_name" => "Remember this name?",
        "enter" => "Press Enter?",
        "learn_app" => "Learn how to use this app?",
        "shortcuts" => "Use these shortcuts?",
        _ => "Allow this?",
    }
}

/// The title of a question in words, from who asks it: a routine by its
/// name, or Jatayu.
pub fn question_title(from: &str) -> String {
    match from.trim() {
        "" => format!("{ASSISTANT_NAME} has a question"),
        from => format!("{from} has a question"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_says_who_asks_and_never_only_a_name() {
        assert_eq!(question_title(" "), "Jatayu has a question");
        assert_eq!(question_title("Morning mail"), "Morning mail has a question");
        assert_eq!(ask_title("keep"), "Save this?");
        assert_eq!(ask_title("something new"), "Allow this?");
    }
}
