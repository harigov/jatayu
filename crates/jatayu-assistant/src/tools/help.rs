//! Help: what the assistant answers "how do I…" and "what does … mean" from.
//!
//! The pages are the ones the window shows behind its `?`, Markdown files in
//! `ui/src/help/`, compiled in. One text for both, so what the assistant says
//! a button does is what the page says it does, and neither is a guess from
//! what software like this usually has.
//!
//! The ranking is `ui/src/lib/help/help.ts`'s, written again: change both.
//! Nothing here comes from the vault, so what is read arms no taint.

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Args, Domain, Hears, Tool, ToolContext, schema, text};
use jatayu_core::error::Result;

macro_rules! pages {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_str!(concat!("../../../../ui/src/help/", $id, ".md")))),*]
    };
}

/// Every page, by the name of its file. A page added to the folder is added
/// here: `every_page_in_the_folder_is_here` says so when it is not.
const FILES: &[(&str, &str)] = pages![
    "welcome",
    "getting-started",
    "home",
    "assistant",
    "tasks",
    "calendar",
    "mail",
    "notes",
    "journal",
    "library",
    "feed",
    "files",
    "money",
    "health",
    "screen-time",
    "practice",
    "sessions",
    "goals",
    "karma",
    "briefs",
    "routines",
    "memory",
    "meetings",
    "voice",
    "search-and-shortcuts",
    "touch",
    "notifications",
    "activity",
    "ai-models",
    "connections",
    "privacy",
    "backup",
    "devices",
    "sharing",
    "appearance",
    "troubleshooting",
    "glossary",
];

/// How many sections one search answers with, and how long each may be. A
/// question is answered by one or two; the rest are there for the next one.
const RESULTS: usize = 5;
const SECTION_CHARS: usize = 1_400;

struct Page {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    words: &'static str,
    body: &'static str,
    /// Each heading and the text under it; the first has no heading.
    sections: Vec<(&'static str, &'static str)>,
}

/// The two-minute videos on the website, and which pages each belongs on: the
/// window's own list (`ui/src/lib/help/videos.ts`).
#[derive(Deserialize)]
struct Video {
    id: String,
    title: String,
    help: Vec<String>,
}

static VIDEOS: LazyLock<Vec<Video>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../ui/src/lib/help/videos.json"))
        .unwrap_or_default()
});

/// The videos about a page, each a link somebody can press.
fn videos(page: &str) -> Vec<String> {
    VIDEOS
        .iter()
        .filter(|v| v.help.iter().any(|h| h == page))
        .map(|v| format!("[{}](https://getjatayu.app/learn/#{})", v.title, v.id))
        .collect()
}

static PAGES: LazyLock<Vec<Page>> =
    LazyLock::new(|| FILES.iter().filter_map(|(id, source)| parse(id, source)).collect());

fn parse(id: &'static str, source: &'static str) -> Option<Page> {
    let (head, body) = source.strip_prefix("---\n")?.split_once("\n---\n")?;
    let said = |key: &str| {
        head.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
            .map(str::trim)
            .unwrap_or_default()
    };
    let body = body.trim();
    let mut sections = Vec::new();
    let mut rest = body;
    if !rest.starts_with("## ") {
        let end = rest.find("\n## ").unwrap_or(rest.len());
        sections.push(("", rest[..end].trim()));
        rest = rest[end..].trim_start();
    }
    while let Some(after) = rest.strip_prefix("## ") {
        let end = after.find("\n## ").unwrap_or(after.len());
        let (heading, text) = after[..end].split_once('\n').unwrap_or((&after[..end], ""));
        sections.push((heading.trim(), text.trim()));
        rest = after[end..].trim_start();
    }
    let (title, about) = (said("title"), said("about"));
    (!title.is_empty()).then_some(Page { id, title, about, words: said("words"), body, sections })
}

pub(super) static TOOLS: &[Tool] = &[Tool {
    hears: Some(Hears::Own),
    // The pages come with the app: nothing of the person's is in them.
    draws_from: &[Domain::Agent],
    ..tool!(
        "search_help",
        Read,
        Agent,
        schema(
            vec![
                (
                    "query",
                    text(
                        "What they want to know, in a few plain words: \"snooze mail\", \"karma\"."
                    )
                ),
                (
                    "page",
                    text("A page's id from an earlier answer, to read the whole of it instead.")
                ),
            ],
            &[]
        ),
        "Jatayu's own help pages: what each app and setting is for, how to do something in Jatayu, \
         where a setting is, what a word on screen means, what is encrypted and what leaves the \
         computer. `videos` are two-minute videos on the subject: offer one when they are new to \
         it. Search it before answering any question about Jatayu itself, and answer from \
         what it says.",
        run_search_help
    )
}];

fn run_search_help(_: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    if let Some(id) = args.opt_str("page").map(str::trim).filter(|id| !id.is_empty()) {
        let Some(page) = PAGES.iter().find(|p| p.id == id || p.title.eq_ignore_ascii_case(id))
        else {
            let ids: Vec<_> = PAGES.iter().map(|p| p.id).collect();
            return Err(args.bad(format!("no help page {id:?}; the pages are {}", ids.join(", "))));
        };
        return Ok(json!({
            "page": page.id,
            "title": page.title,
            "text": plain(page.body),
            "videos": videos(page.id),
        }));
    }
    let query = args.opt_str("query").unwrap_or_default();
    let found = search(query);
    if found.is_empty() {
        let pages: Vec<_> = PAGES
            .iter()
            .map(|p| json!({ "page": p.id, "title": p.title, "about": p.about }))
            .collect();
        return Ok(json!({ "results": [], "pages": pages }));
    }
    let results: Vec<_> = found
        .into_iter()
        .map(|(page, (heading, text))| {
            let mut text = plain(text);
            if let Some((at, _)) = text.char_indices().nth(SECTION_CHARS) {
                text.truncate(at);
                text.push('\u{2026}');
            }
            json!({
                "page": page.id,
                "title": page.title,
                "section": heading,
                "text": text,
                "videos": videos(page.id),
            })
        })
        .collect();
    Ok(json!({ "results": results }))
}

/// Links as their words: `[Settings → Mail](settings:sorting)` reads the same
/// without its address, which means nothing outside the panel.
fn plain(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(open) = rest.find('[') {
        let Some((label, address)) = rest[open + 1..].split_once("](") else { break };
        let ours = address.starts_with("settings:") || address.starts_with("help:");
        match address.find(')') {
            Some(close) if ours && !label.contains(['[', '\n']) => {
                out.push_str(&rest[..open]);
                out.push_str(label);
                rest = &address[close + 1..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out + rest
}

/// Words that say nothing about which page is meant.
const COMMON: &[&str] = &[
    "about", "all", "an", "and", "any", "are", "as", "at", "be", "can", "do", "does", "for",
    "from", "get", "have", "how", "if", "in", "into", "is", "it", "its", "jatayu", "make", "many",
    "me", "mean", "means", "much", "my", "not", "of", "on", "or", "should", "so", "that", "the",
    "then", "there", "this", "to", "too", "use", "what", "when", "where", "which", "who", "why",
    "will", "with", "work", "works", "you", "your",
];

fn flat(text: &str) -> String {
    text.to_lowercase().replace(['\'', '\u{2019}'], "")
}

/// Enough to match "snoozing" with "snooze": the word without its ending.
fn stem(word: &str) -> &str {
    if word.len() <= 4 {
        return word;
    }
    ["ings", "ing", "ies", "ed", "es", "e", "s", "y"]
        .iter()
        .find_map(|end| word.strip_suffix(end))
        .unwrap_or(word)
}

fn terms(query: &str) -> Vec<String> {
    let query = flat(query);
    let all: Vec<&str> =
        query.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 1).collect();
    let said: Vec<&str> = all.iter().copied().filter(|w| !COMMON.contains(w)).collect();
    let mut out: Vec<String> = Vec::new();
    for word in if said.is_empty() { all } else { said } {
        let word = stem(word).to_string();
        if !out.contains(&word) {
            out.push(word);
        }
    }
    out
}

/// How often `term` starts a word of `text`, `most` at most.
fn times(text: &str, term: &str, most: usize) -> f64 {
    text.match_indices(term)
        .filter(|(at, _)| !text[..*at].ends_with(|c: char| c.is_ascii_alphanumeric()))
        .take(most)
        .count() as f64
}

type Hit = (&'static Page, (&'static str, &'static str));

fn search(query: &str) -> Vec<Hit> {
    let terms = terms(query);
    let mut hits: Vec<(f64, Hit)> = Vec::new();
    if terms.is_empty() {
        return Vec::new();
    }
    for page in PAGES.iter() {
        let (title, words, about, whole) =
            (flat(page.title), flat(page.words), flat(page.about), flat(page.body));
        let found: Vec<&String> = terms
            .iter()
            .filter(|t| [&title, &words, &about, &whole].iter().any(|text| times(text, t, 1) > 0.0))
            .collect();
        let share = found.len() as f64 / terms.len() as f64;
        if share < 0.6 {
            continue;
        }
        let base: f64 = share
            * found
                .iter()
                .map(|t| {
                    times(&title, t, 1) * 8.0
                        + times(&words, t, 1) * 6.0
                        + times(&about, t, 1) * 2.0
                })
                .sum::<f64>();
        let mut mine: Vec<(f64, Hit)> = page
            .sections
            .iter()
            .map(|section| {
                let (heading, text) = (flat(section.0), flat(section.1));
                let own: f64 = terms
                    .iter()
                    .map(|t| times(&heading, t, 1) * 7.0 + times(&text, t, 4) * 1.5)
                    .sum();
                (own + base * if section.0.is_empty() { 1.0 } else { 0.5 }, (page, *section))
            })
            .filter(|(score, _)| *score > 0.0)
            .collect();
        mine.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.extend(mine.into_iter().take(2));
    }
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    hits.into_iter().take(RESULTS).map(|(_, hit)| hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_in_the_folder_is_here() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/src/help");
        let mut there: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.strip_suffix(".md").map(str::to_string))
            .collect();
        let mut here: Vec<String> = FILES.iter().map(|(id, _)| id.to_string()).collect();
        there.sort();
        here.sort();
        assert_eq!(here, there, "a help page is missing from FILES, or gone from the folder");
        assert_eq!(PAGES.len(), FILES.len(), "a page does not parse");
    }

    #[test]
    fn every_video_belongs_on_a_page() {
        assert!(!VIDEOS.is_empty(), "videos.json does not parse");
        for video in VIDEOS.iter() {
            assert!(!video.help.is_empty(), "{} is on no page", video.id);
            for page in &video.help {
                assert!(PAGES.iter().any(|p| p.id == page), "{}: no page {page}", video.id);
            }
        }
        let mail = "[Mail](https://getjatayu.app/learn/#mail)".to_string();
        assert!(videos("mail").contains(&mail), "{:?}", videos("mail"));
    }

    #[test]
    fn a_plain_question_finds_its_page_first() {
        for (asked, page) in [
            ("how do I snooze an email", "mail"),
            ("what is the screener", "mail"),
            ("unsubscribe from newsletters", "mail"),
            ("what does karma mean", "karma"),
            ("connect my bank", "money"),
            ("set a budget", "money"),
            ("how is my data encrypted", "privacy"),
            ("I forgot my password", "privacy"),
            ("restore a backup", "backup"),
            ("move to a new computer", "backup"),
            ("use it on my phone", "devices"),
            ("change the theme", "appearance"),
            ("dark mode", "appearance"),
            ("keyboard shortcuts", "search-and-shortcuts"),
            ("what can I swipe on my phone", "touch"),
            ("add an openrouter key", "ai-models"),
            ("which model should I use", "ai-models"),
            ("record a meeting", "meetings"),
            ("dictate text", "voice"),
            ("subscribe to a podcast", "feed"),
            ("flashcards", "practice"),
            ("log a workout", "health"),
            ("limit time on a website", "screen-time"),
            ("morning brief", "briefs"),
            ("run something every monday", "routines"),
            ("what do you remember about me", "memory"),
            ("invite my family to a server", "sharing"),
            ("too many notifications", "notifications"),
            ("break down a goal into a plan", "goals"),
            ("subscribe to a google calendar", "calendar"),
            ("import from day one", "journal"),
        ] {
            let found: Vec<_> = search(asked).iter().map(|(p, _)| p.id).collect();
            assert!(found.iter().take(2).any(|id| *id == page), "{asked:?} found {found:?}");
        }
    }

    #[test]
    fn a_link_of_ours_is_read_as_its_words() {
        assert_eq!(
            plain("Open [Settings → Mail](settings:sorting), or [see](https://example.com) [x]."),
            "Open Settings → Mail, or [see](https://example.com) [x]."
        );
    }

    #[test]
    fn a_question_help_does_not_answer_lists_the_pages() {
        assert!(search("zxqv").is_empty());
        assert!(search("  ").is_empty());
    }
}
