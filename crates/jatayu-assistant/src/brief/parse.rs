//! Reading a model's answer apart into a brief and its script.

use super::*;
use jatayu_core::news::script::{Script, ScriptSpeaker};
use jiff::civil::Date;

// ---- reading the answer ---------------------------------------------------

/// The model's answer, taken apart. See the module doc for the shape.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub headline: String,
    pub parts: Vec<BriefPart>,
    pub spoken: String,
}

/// Take the model's answer apart into a headline, sections and the spoken
/// brief, forgiving about everything a model gets slightly wrong: chatter
/// before the headline, a missing headline, a heading with no `{section}`, a
/// missing spoken half (made from the written one).
pub fn parse(text: &str) -> Parsed {
    let (written, spoken) = split_spoken(text);
    let mut headline = String::new();
    let mut parts: Vec<BriefPart> = Vec::new();
    let mut current: Option<BriefPart> = None;
    let mut before = String::new();

    for line in written.lines() {
        let trimmed = line.trim();
        if headline.is_empty()
            && current.is_none()
            && let Some(h) = trimmed.strip_prefix("# ")
        {
            headline = h.trim().to_string();
            before.clear();
            continue;
        }
        if let Some(title) = trimmed.strip_prefix("## ") {
            if let Some(part) = current.take() {
                parts.push(part);
            } else if !before.trim().is_empty() {
                parts.push(BriefPart {
                    section: None,
                    title: String::new(),
                    body: before.trim().to_string(),
                });
                before.clear();
            }
            let (title, section) = heading_parts(title);
            current = Some(BriefPart { section, title, body: String::new() });
            continue;
        }
        match current.as_mut() {
            Some(part) => {
                part.body.push_str(line);
                part.body.push('\n');
            }
            None => {
                before.push_str(line);
                before.push('\n');
            }
        }
    }
    if let Some(part) = current.take() {
        parts.push(part);
    } else if !before.trim().is_empty() {
        // No headings at all: the whole answer is one part, and its first
        // line, if there was no headline, stands in for one.
        let body = before.trim().to_string();
        if headline.is_empty() {
            let (first, rest) = body.split_once('\n').unwrap_or((&body, ""));
            headline = plain(first);
            if !rest.trim().is_empty() {
                parts.push(BriefPart {
                    section: None,
                    title: String::new(),
                    body: rest.trim().to_string(),
                });
            }
        } else {
            parts.push(BriefPart { section: None, title: String::new(), body });
        }
    }
    for part in &mut parts {
        part.body = part.body.trim().to_string();
    }
    // Sections but no `# ` line: the first line before them -- often the
    // headline written in bold instead -- stands in for one.
    if headline.is_empty()
        && let Some(first) = parts.first_mut()
        && first.title.is_empty()
    {
        let body = std::mem::take(&mut first.body);
        let (line, rest) = body.split_once('\n').unwrap_or((&body, ""));
        headline = plain(line);
        first.body = rest.trim().to_string();
    }
    parts.retain(|p| !p.body.is_empty() || !p.title.is_empty());

    let spoken = spoken.trim().to_string();
    let spoken = if spoken.is_empty() { speakable_from(&headline, &parts) } else { spoken };
    Parsed { headline, parts, spoken }
}

/// The written half and the spoken half. The marker is matched loosely --
/// any line that is "spoken" between runs of dashes -- because "---Spoken---"
/// is the same intent.
fn split_spoken(text: &str) -> (&str, &str) {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        let word = t.trim_matches(|c: char| c == '-' || c == '=' || c.is_whitespace());
        if t.starts_with("--") && word.eq_ignore_ascii_case("spoken") {
            return (&text[..at], &text[at + line.len()..]);
        }
        at += line.len();
    }
    (text, "")
}

/// "Your day {schedule}" as its title and section.
fn heading_parts(title: &str) -> (String, Option<BriefSection>) {
    let title = title.trim();
    if let Some(open) = title.rfind('{')
        && title.ends_with('}')
    {
        let id = &title[open + 1..title.len() - 1];
        let name = title[..open].trim().to_string();
        return (name, BriefSection::parse(id));
    }
    (title.to_string(), None)
}

/// A spoken brief made from a written one, for a model that forgot to write
/// one: the headline and each section, Markdown taken out.
pub fn speakable_from(headline: &str, parts: &[BriefPart]) -> String {
    let mut out = String::new();
    if !headline.trim().is_empty() {
        out.push_str(&plain(headline));
        out.push_str("\n\n");
    }
    for part in parts {
        if !part.title.trim().is_empty() {
            let title = plain(&part.title);
            out.push_str(title.trim_end_matches('.'));
            out.push_str(".\n");
        }
        for line in part.body.lines() {
            let line = plain(line);
            if line.is_empty() {
                continue;
            }
            out.push_str(&line);
            if !line.ends_with(['.', '!', '?', ':']) {
                out.push('.');
            }
            out.push('\n');
        }
        out.push('\n');
    }
    out.trim().to_string()
}

/// What a day's podcast is called: its script's title, and its audio's name in
/// the files folder.
pub fn podcast_title(day: Date) -> String {
    format!("{day} Daily podcast")
}

/// The script a podcast's spoken half is: for one narrator, a line a
/// paragraph; for several `speakers`, a line a turn, each headed `NAME:`.
///
/// What a model leaves in despite being told not to -- bold, bullets, link
/// targets -- is taken out line by line. With several speakers only a name that
/// is a configured speaker's (its id or its name, whatever the case) heads a
/// line, so "Now: to the markets." is something said, not a speaker called
/// Now; unheaded paragraphs are the first speaker's, and every speaker keeps
/// the name and voice they were given.
pub fn script(title: &str, spoken: &str, speakers: &[ScriptSpeaker]) -> Script {
    let spoken = spoken.lines().map(plain).collect::<Vec<_>>().join("\n");
    match speakers {
        [] => Script::narrated(title, &spoken),
        [only] => {
            let mut script = Script::narrated(title, &spoken);
            for line in &mut script.lines {
                line.speaker = only.id.clone();
            }
            script.speakers = vec![only.clone()];
            script
        }
        [lead, ..] => Script::parse_known(title, &spoken, &lead.id, speakers),
    }
}

/// One line of Markdown as plain words: list markers, emphasis, code ticks and
/// link targets taken out.
pub(super) fn plain(line: &str) -> String {
    let mut s = line.trim();
    for marker in ["- ", "* ", "+ ", "> "] {
        if let Some(rest) = s.strip_prefix(marker) {
            s = rest;
        }
    }
    let s = s.trim_start_matches('#').trim();
    // A numbered list item: "1. ", "12) ".
    let s = match s.find(['.', ')']) {
        Some(i) if i > 0 && i <= 3 && s[..i].chars().all(|c| c.is_ascii_digit()) => {
            s[i + 1..].trim()
        }
        _ => s,
    };
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '_' | '`' => {}
            // "[text](url)" keeps the text.
            ']' if chars.peek() == Some(&'(') => {
                for c in chars.by_ref() {
                    if c == ')' {
                        break;
                    }
                }
            }
            '[' => {}
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    use jiff::civil::date;

    #[test]
    fn a_well_formed_answer_comes_apart_into_its_sections() {
        let text = "Here it is.\n\n# A light Saturday: two meetings after lunch.\n\n\
                    ## Your day {schedule}\n- **2 pm** Acme renewal\n\n\
                    ## Due today {tasks}\nThe grant report.\n\n\
                    --- spoken ---\nGood morning, Sam. Two meetings today.";
        let parsed = parse(text);
        assert_eq!(parsed.headline, "A light Saturday: two meetings after lunch.");
        assert_eq!(parsed.parts.len(), 2);
        assert_eq!(parsed.parts[0].section, Some(BriefSection::Schedule));
        assert_eq!(parsed.parts[0].title, "Your day");
        assert_eq!(parsed.parts[0].body, "- **2 pm** Acme renewal");
        assert_eq!(parsed.parts[1].section, Some(BriefSection::Tasks));
        assert_eq!(parsed.spoken, "Good morning, Sam. Two meetings today.");
    }

    #[test]
    fn one_thing_to_try_is_last_and_on_for_the_morning_and_weekly_only() {
        assert_eq!(BriefSection::ALL.last(), Some(&BriefSection::Growth));
        assert_eq!(BriefSection::Growth.title(BriefKind::Morning), "One thing to try");
        assert!(BriefSection::defaults(BriefKind::Morning).contains(&BriefSection::Growth));
        assert!(BriefSection::defaults(BriefKind::Weekly).contains(&BriefSection::Growth));
        assert!(!BriefSection::defaults(BriefKind::Evening).contains(&BriefSection::Growth));
        assert!(BriefSection::Growth.offered(BriefKind::Evening));
        assert!(!BriefSection::Growth.offered(BriefKind::Podcast));
        let guidance = BriefSection::Growth.guidance(BriefKind::Morning);
        assert!(guidance.contains("nothing it does not say"), "{guidance}");
        let parsed = parse("# H\n\n## One thing to try {growth}\nTry three lines.\n");
        assert_eq!(parsed.parts[0].section, Some(BriefSection::Growth));
    }

    #[test]
    fn a_missing_spoken_half_is_made_from_the_written_one() {
        let parsed = parse("# Quiet day.\n\n## Due today {tasks}\n- **File** the expenses\n");
        assert_eq!(parsed.spoken, "Quiet day.\n\nDue today.\nFile the expenses.");
    }

    #[test]
    fn the_marker_is_found_however_it_is_dashed() {
        let parsed = parse("# Day.\n\n## Weather {weather}\nRain.\n\n---Spoken---\nRain later.");
        assert_eq!(parsed.spoken, "Rain later.");
        assert_eq!(parsed.parts[0].body, "Rain.");
    }

    #[test]
    fn an_answer_with_no_headings_still_has_a_headline() {
        let parsed = parse("Nothing much today.\nEnjoy the quiet.");
        assert_eq!(parsed.headline, "Nothing much today.");
        assert_eq!(parsed.parts.len(), 1);
        assert_eq!(parsed.parts[0].body, "Enjoy the quiet.");
    }

    #[test]
    fn a_bold_first_line_stands_in_for_a_missing_headline() {
        let parsed = parse("**A light Saturday.**\n\n## Your day {schedule}\nTwo meetings.");
        assert_eq!(parsed.headline, "A light Saturday.");
        assert_eq!(parsed.parts.len(), 1);
        assert_eq!(parsed.parts[0].section, Some(BriefSection::Schedule));
    }

    #[test]
    fn a_heading_with_an_unknown_id_keeps_its_title() {
        let parsed = parse("# H\n\n## Odds and ends {misc}\nA thing.");
        assert_eq!(parsed.parts[0].section, None);
        assert_eq!(parsed.parts[0].title, "Odds and ends");
    }

    #[test]
    fn the_markdown_for_a_person_has_no_section_ids() {
        let parsed = parse("# H\n\n## Your day {schedule}\nBody.\n\n--- spoken ---\nSaid.");
        let brief = Brief {
            kind: BriefKind::Morning,
            day: date(2026, 11, 21),
            headline: parsed.headline,
            parts: parsed.parts,
            spoken: parsed.spoken,
            script: None,
            audio: None,
            digest: BriefDigest::default(),
        };
        assert_eq!(brief.markdown(), "# H\n\n## Your day\n\nBody.");
    }

    #[test]
    fn plain_takes_markdown_out_of_a_line() {
        assert_eq!(
            plain("- **Bold** and _soft_ [link](https://x.y) `code`"),
            "Bold and soft link code"
        );
        assert_eq!(plain("12. Twelfth"), "Twelfth");
        assert_eq!(plain("### A heading"), "A heading");
    }

    #[test]
    fn a_bottom_line_between_the_headline_and_the_first_section_is_kept_as_the_intro() {
        let answer = "# The **2 pm with Petra** is the day.\n\n\
                      - Read the Acme renewal draft before 2 pm.\n\
                      - Reply to Tom, who has waited three days.\n\n\
                      ## Your day {schedule}\nTwo meetings.\n\n\
                      --- spoken ---\nGood morning, Sam. Two things today.";
        let parsed = parse(answer);
        assert_eq!(parsed.headline, "The **2 pm with Petra** is the day.");
        assert_eq!(parsed.parts.len(), 2);
        assert_eq!(parsed.parts[0].section, None);
        assert_eq!(parsed.parts[0].title, "");
        assert!(parsed.parts[0].body.starts_with("- Read the Acme renewal draft"));
        assert_eq!(parsed.parts[1].section, Some(BriefSection::Schedule));
        // And it reaches the chat and the email, where the page's intro is not drawn.
        let brief = Brief {
            kind: BriefKind::Morning,
            day: date(2026, 11, 24),
            headline: parsed.headline,
            parts: parsed.parts,
            spoken: parsed.spoken,
            script: None,
            audio: None,
            digest: BriefDigest::default(),
        };
        let md = brief.markdown();
        assert!(md.starts_with("# The **2 pm with Petra** is the day.\n\n- Read the Acme"), "{md}");
        assert!(md.contains("\n\n## Your day\n\nTwo meetings."), "{md}");
    }

    #[test]
    fn a_podcasts_answer_comes_apart_into_a_script_for_one_narrator() {
        let answer = "# Chips and a quiet week.\n\n## Chips\n- **A big fab** (Stratechery): says so\n\n\
                      --- spoken ---\nChips lead today.\n\n**Stratechery** argues the fab is late.\n\n- Then: the markets.";
        let parsed = parse(answer);
        assert_eq!(parsed.headline, "Chips and a quiet week.");
        assert_eq!(parsed.parts[0].title, "Chips");
        let script = script("2026-11-22 Daily podcast", &parsed.spoken, &[]);
        assert_eq!(script.title, "2026-11-22 Daily podcast");
        assert_eq!(script.lines.len(), 3);
        assert_eq!(script.lines[1].text, "Stratechery argues the fab is late.");
        assert_eq!(script.lines[2].text, "Then: the markets.", "markup is taken out");
        assert!(script.lines.iter().all(|l| l.speaker == jatayu_core::news::script::NARRATOR));
        assert_eq!(
            script.text(),
            "Chips lead today.\n\nStratechery argues the fab is late.\n\nThen: the markets."
        );
    }

    #[test]
    fn a_podcast_for_two_speakers_keeps_who_says_what_and_their_voices() {
        let mut maya = ScriptSpeaker::new("maya", "Maya");
        maya.voice = Some("alba".into());
        let leo = ScriptSpeaker::new("leo", "Leo");
        let text = "MAYA: Welcome. I'm Maya.\n\n**Leo:** And I'm Leo. Chips first.\n\n\
                    An unlabelled line is the first speaker's.\n\n\
                    Now: to the markets.\n\nSTRANGER: Not on the list.";
        let script = script("T", text, &[maya.clone(), leo.clone()]);
        let said: Vec<_> = script.lines.iter().map(|l| l.speaker.as_str()).collect();
        // A name that is nobody's is something said, not a speaker.
        assert_eq!(said, vec!["maya", "leo", "maya", "maya", "maya"]);
        assert_eq!(script.lines[1].text, "And I'm Leo. Chips first.");
        assert_eq!(script.lines[3].text, "Now: to the markets.");
        assert_eq!(script.lines[4].text, "STRANGER: Not on the list.");
        assert_eq!(script.speaker("maya").unwrap().voice.as_deref(), Some("alba"));
        assert_eq!(script.speaker("leo").unwrap().name, "Leo");
        assert!(script.speaker("now").is_none() && script.speaker("stranger").is_none());

        // One configured speaker says everything, under its own id.
        let only = super::script("T", "One.\n\nTwo.", &[leo]);
        assert!(only.lines.iter().all(|l| l.speaker == "leo"));
        assert_eq!(only.speakers.len(), 1);
    }
}
