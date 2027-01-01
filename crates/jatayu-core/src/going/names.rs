//! When what is read on a screen is the name that was said.
//!
//! Two readings are kept apart everywhere. A line [`is`] a name only when it
//! says that and no more, and only that is ever clicked. Anything that may be
//! it is put to the person instead.

use crate::text::without_accents;

/// `text` as it is compared: lower case, no accents, one kind of quote and of
/// dash, one space between words, and no dots a list cut it short with.
pub fn plain(text: &str) -> String {
    let text: String = without_accents(text)
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect();
    let text = text.replace('\u{2026}', "...");
    let text = text.trim().trim_end_matches('.');
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` in [`plain`], without the sign some write before what a name is of:
/// nobody says it, and "#design" is design.
fn said(text: &str) -> String {
    let text = plain(text);
    match text.trim_start_matches(['#', '@']).trim_start() {
        "" => text,
        name => name.to_string(),
    }
}

/// Whether `line` says `name` and nothing else, but for what an icon in front
/// of it was read as: "Q Search", "国Import session", "C3No project".
pub fn is(line: &str, name: &str) -> bool {
    let wanted = said(name);
    if wanted.is_empty() {
        return false;
    }
    said(line) == wanted || without_icon(line).is_some_and(|line| said(line) == wanted)
}

/// `name`, which `line` [`is`], as it is written there: without an icon, and
/// with the capitals nobody can hear.
pub fn as_written(line: &str, name: &str) -> String {
    let line = line.trim();
    let wanted = said(name);
    [Some(line), without_icon(line)]
        .into_iter()
        .flatten()
        .find(|line| said(line) == wanted)
        .unwrap_or(name)
        .trim_end_matches(['.', '\u{2026}'])
        .to_string()
}

/// `line` without what may be an icon at its start: one or two characters that
/// are no word, standing alone or running into a capital.
fn without_icon(line: &str) -> Option<&str> {
    let line = line.trim();
    let letter = |c: char| c.is_ascii_alphabetic();
    if let Some((first, rest)) = line.split_once(' ') {
        let mut chars = first.chars();
        let alone = match (chars.next(), chars.next(), chars.next()) {
            // One letter and a name after it is an icon far more often than
            // it is an initial.
            (Some(_), None, _) => true,
            (Some(a), Some(b), None) => !(letter(a) && letter(b)),
            _ => false,
        };
        if alone {
            return Some(rest);
        }
    }
    let mut chars = line.char_indices();
    let (_, first) = chars.next()?;
    if first.is_alphabetic() && !letter(first) {
        // A letter of another script, run into one of ours.
        let (at, next) = chars.next()?;
        return next.is_ascii_uppercase().then(|| &line[at..]);
    }
    let (_, second) = chars.next()?;
    let (at, third) = chars.next()?;
    (letter(first) && second.is_ascii_digit() && third.is_ascii_uppercase()).then(|| &line[at..])
}

/// Whether `line` may be what was meant by `name`: every word of the name is
/// in it, or begins one of its words, or it reads the same but for letters
/// that are easily taken for one another.
pub fn may_be(line: &str, name: &str) -> bool {
    let begun = |word: &str, wanted: &str| wanted.chars().count() > 2 && word.starts_with(wanted);
    has_words(line, name, |word, wanted| word == wanted || begun(word, wanted))
        || (!plain(name).is_empty() && alike(&plain(line)) == alike(&plain(name)))
}

/// Whether each word of `name` is, by `same`, one of those of `line`. A name
/// that is only signs has none.
fn has_words(line: &str, name: &str, same: impl Fn(&str, &str) -> bool) -> bool {
    let (line, name) = (plain(line), plain(name));
    let mut wanted = words(&name).peekable();
    wanted.peek().is_some() && wanted.all(|wanted| words(&line).any(|word| same(word, wanted)))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// With the letters a reader takes for one another made the same.
fn alike(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | 'i' | '|' => 'l',
            c => c,
        })
        .collect()
}

/// How much of `a` and `b` is the same, from 0 to 1: the pairs of letters
/// they share.
fn closeness(a: &str, b: &str) -> f32 {
    let pairs = |text: &str| -> Vec<(char, char)> {
        let text = plain(text);
        words(&text)
            .flat_map(|w| {
                let padded: Vec<char> = std::iter::once(' ').chain(w.chars()).collect();
                padded.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()
            })
            .collect()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    let all = a.len() + b.len();
    if all == 0 {
        return 0.0;
    }
    let shared = a
        .iter()
        .filter(|pair| {
            b.iter().position(|other| other == *pair).map(|i| b.swap_remove(i)).is_some()
        })
        .count();
    2.0 * shared as f32 / all as f32
}

/// How close a name has to be to one that was said to be worth offering.
const CLOSE: f32 = 0.6;

/// Which of `lines` may be meant by `name`, the likeliest first, each once:
/// the ones that [`may_be`] it, or the nearest to it when none is.
pub fn candidates<'a>(
    lines: impl Iterator<Item = &'a str>,
    name: &str,
    most: usize,
) -> Vec<String> {
    let mut found: Vec<(Fit, f32, String)> = Vec::new();
    for line in lines {
        let line = without_icon(line).unwrap_or(line).trim();
        let close = closeness(line, name);
        let fit = match () {
            () if has_words(line, name, |word, wanted| word == wanted) => Fit::Words,
            () if may_be(line, name) => Fit::Begun,
            () if close >= CLOSE => Fit::Near,
            () => continue,
        };
        if !found.iter().any(|(_, _, other)| plain(other) == plain(line)) {
            found.push((fit, close, line.to_string()));
        }
    }
    let any = found.iter().any(|(fit, ..)| *fit != Fit::Near);
    found.retain(|(fit, ..)| *fit != Fit::Near || !any);
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    found.into_iter().take(most).map(|(_, _, line)| line).collect()
}

/// How a line fits a name, the best first. "Nick Alvarez" comes before
/// "#nicknames" for Nick, however much longer it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// All its words are there.
    Words,
    /// It [`may_be`] it all the same.
    Begun,
    Near,
}

/// Whether a window's title says that `name` is what is open in it.
pub fn titled(title: &str, name: &str) -> bool {
    in_title(title, name).is_some()
}

/// `name` as a window's title has it, when that says it is what is open: it is
/// one of the parts a title is made of. "Nick Alvarez (DM) - Acme - Slack".
pub fn in_title<'a>(title: &'a str, name: &str) -> Option<&'a str> {
    let wanted = said(name);
    if wanted.is_empty() {
        return None;
    }
    let parts = title
        .split([':', '|', '\u{b7}', '\u{2022}', '(', ')', '[', ']'])
        .flat_map(|part| part.split(" \u{2014} "))
        .flat_map(|part| part.split(" \u{2013} "))
        .flat_map(|part| part.split(" - "));
    std::iter::once(title).chain(parts).map(str::trim).find(|part| said(part) == wanted)
}

/// Whether what was said, `said`, is the application called `app`: its name,
/// or some whole words of it. "Chrome" is Google Chrome, and so is "my Chrome".
pub fn is_app(app: &str, said: &str) -> bool {
    let (app, said) = (plain(app), plain(said));
    let app: Vec<&str> = words(&app).collect();
    let said: Vec<&str> = words(&said).collect();
    let said = match said.as_slice() {
        ["the" | "my", rest @ ..] if !rest.is_empty() => rest,
        said => said,
    };
    !said.is_empty() && app.windows(said.len().min(app.len()).max(1)).any(|part| part == said)
        || app.concat() == said.concat()
}

/// Whether `a` and `b` are the same kind of thing, one or many: "workspace" and
/// "Workspaces".
pub fn same_kind(a: &str, b: &str) -> bool {
    let one = |text: &str| {
        let text = plain(text);
        let text = text.strip_prefix("the ").unwrap_or(&text).to_string();
        text.strip_suffix('s').map(str::to_string).unwrap_or(text)
    };
    let (a, b) = (one(a), one(b));
    !a.is_empty() && a == b
}

/// What somebody is talked to in. One application's window says chats where its
/// own help says conversations, and the person says channels.
const TALKS: &[&str] = &[
    "chat",
    "conversation",
    "channel",
    "person",
    "people",
    "contact",
    "thread",
    "dm",
    "direct message",
];

/// Whether `a` and `b` are likely two words for the same list: looked for only
/// where there is none of the [`same_kind`].
pub fn same_sort(a: &str, b: &str) -> bool {
    let talks = |kind: &str| TALKS.iter().any(|talk| same_kind(talk, kind));
    same_kind(a, b) || (talks(a) && talks(b))
}

/// Whether `said` names the part of a window called `part`: the same words,
/// or all of one in the other. "box" alone is no name of a message box.
pub fn is_part(part: &str, said: &str) -> bool {
    if same_kind(part, said) {
        return true;
    }
    let (part, said) = (plain(part), plain(said));
    let said: Vec<&str> = words(&said).filter(|w| !matches!(*w, "the" | "field")).collect();
    let part: Vec<&str> = words(&part).collect();
    let all = |some: &[&str], of: &[&str]| !some.is_empty() && some.iter().all(|w| of.contains(w));
    !matches!(said.as_slice(), ["box" | "bar" | "list" | "pane" | "area"])
        && (all(&said, &part) || all(&part, &said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_name_only_when_it_says_no_more() {
        assert!(is("Nick Alvarez", "nick alvarez"));
        assert!(is("  Ñick  Álvarez ", "Nick Alvarez"));
        assert!(is("Plan moving the shop to its own...", "Plan moving the shop to its own…"));
        assert!(!is("Nick Alvarez", "Nick"));
        assert!(!is("Archive Nick", "Nick"));
        assert!(!is("Dr Nick", "Nick"));
        assert!(!is("", ""));
        assert!(!is("All", "Ali"), "not even when a reader could take one for the other");
    }

    #[test]
    fn an_icon_read_as_letters_is_not_part_of_the_name() {
        assert!(is("Q Search", "search"));
        assert!(is("# general", "general"));
        assert!(is("#general", "general") && is("general", "#general"));
        assert!(!is("#general-chat", "general") && !is("#", "general"));
        assert_eq!(as_written("#general", "general"), "#general");
        assert!(is(">. Terminal 1", "Terminal 1"));
        assert!(is("国Import session", "Import session"));
        assert!(is("C3No project", "No project"));
        assert!(!is("Chart", "art"));
        assert!(!is("McNick", "Nick"));
        assert!(!is("No project", "project"), "a word of two letters is a word");
    }

    #[test]
    fn what_may_be_meant_is_offered_and_nothing_else() {
        let lines = ["Nick Alvarez", "Nickolas Brown", "Archive workspace", "Nora Quinn"];
        assert_eq!(candidates(lines.into_iter(), "Nick", 5), ["Nick Alvarez", "Nickolas Brown"]);
        assert_eq!(candidates(lines.into_iter(), "Nik Alvares", 5), ["Nick Alvarez"], "misheard");
        assert!(candidates(lines.into_iter(), "billing", 5).is_empty());
        assert!(may_be("All", "Ali"));
        let twice = ["Nick Alvarez", "@ Nick Alvarez"];
        assert_eq!(candidates(twice.into_iter(), "Nick", 5), ["Nick Alvarez"]);
        let begun = ["#nicknames", "Monica Nickels", "Nick Alvarez-Montgomery", "Nick Chen"];
        assert_eq!(
            candidates(begun.into_iter(), "Nick", 3),
            ["Nick Chen", "Nick Alvarez-Montgomery", "#nicknames"],
            "a whole word of it comes first"
        );
        assert!(candidates(lines.into_iter(), "\u{1f389}", 5).is_empty());
    }

    #[test]
    fn a_title_says_what_is_open() {
        assert!(titled("Nick Alvarez (DM) - Acme - Slack", "Nick Alvarez"));
        assert!(titled("browser — Paseo", "Browser"));
        assert!(titled("Plan: moving - Notes", "plan: moving - notes"));
        assert_eq!(in_title("(2) Nick Alvarez | Slack", "nick alvarez"), Some("Nick Alvarez"));
        assert_eq!(in_title("#general - Team chat", "general"), Some("#general"));
        assert!(!titled("Nick Alvarez (DM) - Acme - Slack", "Nick"));
        assert!(!titled("", "Nick"));
    }

    #[test]
    fn an_application_is_known_by_some_of_its_name() {
        assert!(is_app("Google Chrome", "Chrome"));
        assert!(is_app("Slack", "slack"));
        assert!(is_app("LibreOffice", "libre office"));
        assert!(is_app("Visual Studio Code", "visual studio"));
        assert!(is_app("Text Editor", "the text editor"));
        assert!(is_app("The Unarchiver", "the unarchiver"));
        assert!(!is_app("Slack", "the"));
        assert!(!is_app("Slack", "lack"));
        assert!(!is_app("Code", "VS Code"));
        assert!(!is_app("Slack", ""));
    }

    #[test]
    fn a_part_is_known_by_its_words() {
        assert!(is_part("message box", "the message box"));
        assert!(is_part("message box", "message"));
        assert!(is_part("search", "search box"));
        assert!(is_part("subject", "the Subject field"));
        assert!(!is_part("message box", "search box"));
        assert!(!is_part("message box", "box"));
        assert!(same_kind("Workspaces", "workspace"));
        assert!(!same_kind("workspace", "tab"));
    }
}
