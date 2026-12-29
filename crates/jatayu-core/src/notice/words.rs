//! A notice said aloud or written as mail, and the words the person used.

use super::*;
use jiff::Timestamp;

// ── Words ────────────────────────────────────────────────────────────────

/// What is said aloud: who it is from, then the line, then the question's
/// answers with the recommended one named. No markdown, ids or links. The
/// line is ended as a sentence when it is not already, so a voice pauses
/// before the options rather than running on into them.
pub fn spoken_line(n: &Notice) -> String {
    let mut out = String::new();
    let text = plain(&n.text);
    let title = plain(&n.title);
    if !title.is_empty() && !text.to_lowercase().starts_with(&title.to_lowercase()) {
        out.push_str(&title);
        if !text.is_empty() {
            out.push_str(": ");
        }
    }
    out.push_str(&text);
    let ended = |c: char| matches!(c, '.' | '!' | '?' | '\u{2026}' | '"' | '\u{201d}');
    if !out.is_empty() && !out.ends_with(ended) {
        out.push('.');
    }
    if !n.answers.is_empty() {
        let labels: Vec<String> = n.answers.iter().map(|a| plain(&a.label)).collect();
        out.push_str(&format!(" Your options: {}.", labels.join(", ")));
        if let Some(rec) = n.recommended_answer() {
            out.push_str(&format!(" I'd say {}.", plain(&rec.label)));
        }
    }
    out
}

/// What is emailed to the person's own address: plain text, with the title
/// on its own line, a blank line, then the text; when it has answers, a
/// blank line, one `- label` line per answer, and how to open Jatayu to
/// answer.
pub fn mail_text(n: &Notice) -> String {
    let mut out = format!("{}\n\n{}", n.title, n.text);
    if !n.answers.is_empty() {
        out.push_str("\n\n");
        for (i, a) in n.answers.iter().enumerate() {
            let mark = if n.recommended == Some(i) { " (recommended)" } else { "" };
            out.push_str(&format!("- {}{mark}\n", one_line(&a.label)));
        }
        out.push_str("\nOpen Jatayu to answer.");
    }
    out
}

/// `s` on one line: every run of whitespace, line breaks included, one
/// space. A notice's line is one line by design; a stranger's line break
/// must not start a list or a heading in a message.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "While you were out": what came in since `since`, grouped by source,
/// with what still needs them first. `None` when nothing did. Plain text,
/// for a channel to dress: [`spoken_line`] reads it.
pub fn away_digest(log: &NoticeLog, since: Timestamp) -> Option<String> {
    let recent: Vec<&Notice> = log
        .notices
        .iter()
        .filter(|n| n.created_at >= since)
        .filter(|n| !source(&n.source).is_some_and(|s| s.own_action))
        .collect();
    if recent.is_empty() {
        return None;
    }
    let needs: Vec<&&Notice> = recent.iter().filter(|n| n.needs_answer()).collect();
    let mut out = String::new();
    if !needs.is_empty() {
        out.push_str(&format!(
            "{} need{} you: ",
            needs.len(),
            if needs.len() == 1 { "s" } else { "" }
        ));
        let lines: Vec<String> = needs
            .iter()
            .take(5)
            .map(|n| format!("{} ({})", one_line(&n.text), one_line(&n.title)))
            .collect();
        out.push_str(&lines.join("; "));
        out.push_str(". ");
    }
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for n in recent.iter().filter(|n| !n.needs_answer()) {
        let name = source(&n.source).map_or("Other", |s| s.name);
        match counts.iter_mut().find(|(k, _)| *k == name) {
            Some((_, c)) => *c += 1,
            None => counts.push((name, 1)),
        }
    }
    if !counts.is_empty() {
        let parts: Vec<String> = counts.iter().map(|(k, c)| format!("{k}: {c}")).collect();
        out.push_str(&format!("Also: {}.", parts.join(", ")));
    }
    Some(out.trim().to_string())
}

/// "2 from Mail, 1 from Routines and briefs": where several notices came
/// from, in our words alone, so that a lock screen may say it of a roundup.
/// Sources in the order they first appear.
pub fn from_where<'a>(notices: impl IntoIterator<Item = &'a Notice>) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for n in notices {
        let name = source(&n.source).map_or("Everything else", |s| s.name);
        match counts.iter_mut().find(|(k, _)| *k == name) {
            Some((_, c)) => *c += 1,
            None => counts.push((name, 1)),
        }
    }
    let parts: Vec<String> = counts.iter().map(|(k, c)| format!("{c} from {k}")).collect();
    parts.join(", ")
}

/// Lower-case words with punctuation taken out and spaces squeezed: the form
/// [`own_words`], [`matching_request`] and [`Notice::answer_named`] compare.
///
/// Written for what people say and type, in any script:
/// - an apostrophe joins rather than splits, whichever one the keyboard or
///   the recogniser used (`'`, U+2019, U+2018, U+02BC, `` ` ``, U+00B4,
///   U+2032, U+FF07), so "don't" and "dont" are one word;
/// - curly quotes, dashes, ellipses and other punctuation and symbols (CJK,
///   Arabic, Devanagari and fullwidth punctuation, arrows, emoji) are
///   spaces;
/// - letters keep their accents ("cafe" and "café" differ), but an accent
///   typed as a separate mark is joined to its letter first (NFC), so a
///   name a Mac decomposed matches the same name typed elsewhere; marks
///   that are part of a script (a Devanagari vowel sign) stay part of the
///   word;
/// - invisible joiners (soft hyphen, zero-width joiners, variation
///   selectors) are dropped.
pub fn normalize_words(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let joined: String = s.chars().filter(|c| !is_dropped(*c)).collect();
    let lower = joined.to_lowercase();
    let mapped: String = lower.nfc().map(|c| if is_word_break(c) { ' ' } else { c }).collect();
    one_line(&mapped)
}

/// What [`normalize_words`] drops outright: apostrophes, so a contraction
/// stays one word, and characters that are invisible inside a word.
fn is_dropped(c: char) -> bool {
    matches!(
        c,
        '\'' | '\u{2018}'
            | '\u{2019}'
            | '\u{02bc}'
            | '`'
            | '\u{b4}'
            | '\u{2032}'
            | '\u{ff07}'
            | '\u{ad}'
            | '\u{200c}'
            | '\u{200d}'
            | '\u{2060}'
            | '\u{feff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// What [`normalize_words`] reads as a space: whitespace and control
/// characters, ASCII punctuation and symbols, and the punctuation and
/// symbol blocks of the rest of Unicode -- but never a letter or a digit
/// that happens to live in one (U+00AA, U+00B2).
fn is_word_break(c: char) -> bool {
    if c.is_whitespace() || c.is_control() {
        return true;
    }
    if c.is_ascii() {
        return !c.is_ascii_alphanumeric();
    }
    if c.is_alphanumeric() {
        return false;
    }
    matches!(
        c as u32,
        0x00A1..=0x00BF
            | 0x00D7
            | 0x00F7
            | 0x037E
            | 0x0387
            | 0x055A..=0x055F
            | 0x0589..=0x058A
            | 0x05BE
            | 0x05C0
            | 0x05C3
            | 0x05C6
            | 0x05F3..=0x05F4
            | 0x0609..=0x060D
            | 0x061B
            | 0x061D..=0x061F
            | 0x066A..=0x066D
            | 0x06D4
            | 0x0964..=0x0965
            | 0x0970
            | 0x0DF4
            | 0x0E4F
            | 0x0E5A..=0x0E5B
            | 0x10FB
            | 0x1360..=0x1368
            | 0x2000..=0x206F
            | 0x20A0..=0x20CF
            | 0x2100..=0x214F
            | 0x2190..=0x2BFF
            | 0x2E00..=0x2E7F
            | 0x3000..=0x3003
            | 0x3008..=0x3011
            | 0x3014..=0x301F
            | 0x3030
            | 0x303D
            | 0x30FB
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6B
            | 0xFF01..=0xFF0F
            | 0xFF1A..=0xFF20
            | 0xFF3B..=0xFF40
            | 0xFF5B..=0xFF65
            | 0x1F000..=0x1FAFF
    )
}

/// Whether the normalized `needle` is found in the normalized `hay` as
/// whole words, in order: "merge it" is in "tell it to merge it", "merge"
/// is not in "emerge". An empty needle is found nowhere.
pub(super) fn contains_words(hay: &str, needle: &str) -> bool {
    !needle.is_empty() && !hay.is_empty() && format!(" {hay} ").contains(&format!(" {needle} "))
}

/// Whether `words` are the person's own: every one of them, in order, is
/// in what they `said` -- ignoring case and punctuation, as
/// [`normalize_words`] reads them. The test that lets their words be passed
/// on to a helper without being read back, because nobody else wrote them.
pub fn own_words(words: &str, said: &str) -> bool {
    contains_words(&normalize_words(said), &normalize_words(words))
}

/// Whether a recogniser was sure enough of what it heard. `None` -- a
/// recogniser that gives no confidence -- counts as sure here; the sense
/// check still runs.
pub fn sure_enough(confidence: Option<f32>) -> bool {
    confidence.is_none_or(|c| c.is_nan() || c >= MIN_HEARD_CONFIDENCE)
}

/// Text for speech and a lock screen: markdown emphasis, links and
/// backticks taken out, whitespace squeezed.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '_' | '`' | '#' => {}
            '[' => {
                // [label](url) -> label
                let mut label = String::new();
                let mut closed = false;
                for d in chars.by_ref() {
                    if d == ']' {
                        closed = true;
                        break;
                    }
                    label.push(d);
                }
                out.push_str(&label);
                if closed && chars.peek() == Some(&'(') {
                    for d in chars.by_ref() {
                        if d == ')' {
                            break;
                        }
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `s` cut to `max` characters, on a character boundary, with an ellipsis.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

/// `s` cut so that it is at most `max` characters with a last line saying how
/// many of them are not there and then `after`, what can be done about it, or
/// `None` when all of `s` fits. For what somebody is asked to agree to: an ellipsis alone does
/// not say that there was more, or how much.
pub fn clip_saying_how_much(s: &str, max: usize, after: &str) -> Option<String> {
    let total = s.chars().count();
    if total <= max {
        return None;
    }
    let line = |unshown: usize| {
        format!("\u{2026}\n\n{unshown} more characters are not shown here. {after}")
    };
    // Room for the line at its longest: a count of everything.
    let kept = max.saturating_sub(line(total).chars().count());
    let mut out: String = s.chars().take(kept).collect();
    out.push_str(&line(total - kept));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests::mins;
    use super::super::tests::notice;
    use super::super::tests::now;
    use super::*;

    use Urgency::{High, Low, Normal};

    // ── Kept from the contract ──

    #[test]
    fn the_persons_own_words_are_found_in_what_they_said() {
        assert!(own_words("migrate, keep a backup", "Tell chipmunk: migrate, keep a backup."));
        assert!(own_words("Merge it", "tell the pony to merge it"));
        assert!(!own_words("merge it now", "tell the pony to merge it"));
        assert!(!own_words("", "anything"));
        assert!(!own_words("delete everything", "tell it to delete"));
    }

    // ── Words ──

    #[test]
    fn the_spoken_line_says_who_then_what_then_the_options() {
        let n = Notice::new(
            "helpers",
            "Paseo · brave chipmunk",
            "wants to run **migrations** on [prod](https://x.example)",
            High,
            now(),
        )
        .with_answers(
            vec![NoticeAnswer::new("Allow", "allow"), NoticeAnswer::new("Deny", "deny")],
            Some(1),
        );
        assert_eq!(
            spoken_line(&n),
            "Paseo · brave chipmunk: wants to run migrations on prod. Your options: Allow, Deny. I'd say Deny."
        );
        let named = Notice::new("jobs", "Research", "Research is ready", Normal, now());
        assert_eq!(spoken_line(&named), "Research is ready.", "the title is not said twice");
        let asked = Notice::new("mail", "Sam", "Lunch?", Normal, now());
        assert_eq!(spoken_line(&asked), "Sam: Lunch?");
    }

    #[test]
    fn the_mail_text_is_plain_with_the_title_a_line_and_the_answers() {
        let n = Notice::new(
            "helpers",
            "Paseo · brave chipmunk",
            "Finished saved filters.",
            Normal,
            now(),
        );
        assert_eq!(mail_text(&n), "Paseo · brave chipmunk\n\nFinished saved filters.");
        let n = Notice::new(
            "mail",
            "*Sam* [boss](https://evil.example)",
            "Click <a href=\"x\">here</a>\n# now",
            Normal,
            now(),
        )
        .with_answers(
            vec![NoticeAnswer::new("- Yes", "yes"), NoticeAnswer::new("No_thanks\n> quoted", "no")],
            Some(0),
        );
        assert_eq!(
            mail_text(&n),
            "*Sam* [boss](https://evil.example)\n\nClick <a href=\"x\">here</a>\n# now\n\n\
             - - Yes (recommended)\n- No_thanks > quoted\n\nOpen Jatayu to answer."
        );
    }

    #[test]
    fn while_you_were_out_puts_what_needs_them_first() {
        let mut log = NoticeLog::default();
        assert_eq!(away_digest(&log, now()), None);
        let mut before = notice("mail", Normal);
        before.created_at = now() - mins(1);
        log.push(before);
        log.push(Notice::new("app", "Files", "A file could not be added", Low, now()));
        assert_eq!(
            away_digest(&log, now()),
            None,
            "only what came since, and never the person's own"
        );
        log.push(
            Notice::new(
                "helpers",
                "Paseo · brave chipmunk",
                "wants to run\nmigrations",
                High,
                now(),
            )
            .with_answers(vec![NoticeAnswer::new("Allow", "allow")], Some(0)),
        );
        for (title, text) in [("Sam", "Lunch?"), ("Ann", "Hi")] {
            let mut mail = Notice::new("mail", title, text, Normal, now());
            mail.legacy = true;
            log.push(mail);
        }
        let mut reminder = Notice::new("calendar", "Standup", "Starts in 5 minutes", High, now());
        reminder.legacy = true;
        log.push(reminder);
        assert_eq!(
            away_digest(&log, now()).unwrap(),
            "1 needs you: wants to run migrations (Paseo · brave chipmunk). Also: Mail: 2, Calendar: 1."
        );
    }

    #[test]
    fn a_roundup_says_where_its_notices_came_from_and_none_of_their_words() {
        let notices = [
            notice("mail", Normal),
            notice("routines", Normal),
            notice("mail", Normal),
            notice("no such source", Normal),
        ];
        assert_eq!(
            from_where(&notices),
            "2 from Mail, 1 from Routines and briefs, 1 from Everything else"
        );
        assert_eq!(from_where([]), "");
    }

    #[test]
    fn words_compare_across_contractions_quotes_and_accents() {
        assert_eq!(normalize_words("Don't"), "dont");
        assert_eq!(normalize_words("Don\u{2019}t"), "dont");
        assert_eq!(normalize_words("don\u{2018}t"), "dont");
        assert_eq!(normalize_words("don\u{02bc}t"), "dont");
        assert_eq!(
            normalize_words("\u{201c}Merge it,\u{201d} she said\u{2026}"),
            "merge it she said"
        );
        assert_eq!(normalize_words("  auto-save \u{2014} now!  "), "auto save now");
        assert_eq!(normalize_words("Caf\u{e9}"), "caf\u{e9}");
        assert_eq!(
            normalize_words("Cafe\u{301}"),
            "caf\u{e9}",
            "a separate accent joins its letter"
        );
        assert_ne!(normalize_words("caf\u{e9}"), normalize_words("cafe"), "accents are kept");
        assert_eq!(normalize_words("\u{c9}COLE"), "\u{e9}cole");
        assert_eq!(
            normalize_words(
                "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{926}\u{941}\u{928}\u{93f}\u{92f}\u{93e}\u{964}"
            ),
            "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{926}\u{941}\u{928}\u{93f}\u{92f}\u{93e}",
            "a script's own marks stay in the word; its full stop is a space"
        );
        assert_eq!(
            normalize_words("\u{4f60}\u{597d}\u{ff0c}\u{4e16}\u{754c}\u{3002}"),
            "\u{4f60}\u{597d} \u{4e16}\u{754c}"
        );
        assert_eq!(normalize_words("ok \u{1f44d}\u{1f3fd}"), "ok");
        assert_eq!(normalize_words("auto\u{ad}save"), "autosave");
        assert_eq!(normalize_words("\u{bf}Qu\u{e9}?"), "qu\u{e9}");
        assert_eq!(
            normalize_words("x\u{b2}"),
            "x\u{b2}",
            "a digit in a symbol block is still a digit"
        );
        assert_eq!(normalize_words("?! \u{2026}"), "");
    }

    #[test]
    fn the_persons_words_are_theirs_however_the_recogniser_wrote_them() {
        assert!(own_words("don't merge yet", "Tell the pony: dont merge yet."));
        assert!(own_words("Don\u{2019}t merge", "tell it don't merge"));
        assert!(own_words("ship it to Jos\u{e9}", "please ship it to jose\u{301} today"));
        assert!(
            !own_words("ship it to Jos\u{e9}", "please ship it to Jose today"),
            "an accent is part of the name"
        );
        assert!(!own_words("merge", "it will emerge later"), "whole words only");
        assert!(!own_words("!!!", "anything at all"));
        assert!(!own_words("merge", ""));
    }

    #[test]
    fn a_recogniser_is_sure_enough_at_the_threshold_or_when_it_says_nothing() {
        assert!(sure_enough(None));
        assert!(sure_enough(Some(f32::NAN)));
        assert!(sure_enough(Some(MIN_HEARD_CONFIDENCE)));
        assert!(sure_enough(Some(0.99)));
        assert!(!sure_enough(Some(MIN_HEARD_CONFIDENCE - 0.01)));
        assert!(!sure_enough(Some(0.0)));
    }

    #[test]
    fn plain_text_has_no_markdown_left() {
        assert_eq!(
            plain("**Done**: see [the PR](https://x.example/1) `now`\n\n# next"),
            "Done: see the PR now next"
        );
        assert_eq!(plain("an [unclosed bracket"), "an unclosed bracket");
        assert_eq!(plain("[label] (not a link)"), "label (not a link)");
    }

    #[test]
    fn a_text_cut_to_fit_says_how_much_is_not_there() {
        assert_eq!(clip_saying_how_much("short", 200, "Read it there."), None);
        let long = "\u{e9}".repeat(500);
        let cut = clip_saying_how_much(&long, 200, "Read it there.").unwrap();
        assert!(cut.chars().count() <= 200, "{}", cut.chars().count());
        let kept = cut.chars().take_while(|c| *c == '\u{e9}').count();
        assert!(
            cut.ends_with(&format!(
                "{} more characters are not shown here. Read it there.",
                500 - kept
            )),
            "{cut}"
        );
    }

    #[test]
    fn clip_cuts_on_a_character_with_an_ellipsis() {
        assert_eq!(clip("short", 10), "short");
        assert_eq!(clip("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}", 4), "\u{e9}\u{e9}\u{e9}\u{2026}");
    }
}
