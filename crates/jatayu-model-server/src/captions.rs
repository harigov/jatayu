//! What was heard, in the forms it is asked for in.

use jatayu_core::news::transcript::TimedText;
use serde_json::{Value, json};

/// Everything said, as one text.
pub(crate) fn text(said: &[TimedText]) -> String {
    let mut out = String::new();
    for piece in said {
        let piece = piece.text.trim();
        if !piece.is_empty() {
            out.push_str(between(&out, piece));
            out.push_str(piece);
        }
    }
    out
}

/// What goes between what was said before and `next`: a space, but not in a writing
/// that has none between its words.
pub(crate) fn between(before: &str, next: &str) -> &'static str {
    let unspaced = |c: char| {
        // Kana, Chinese characters, their punctuation and full-width forms.
        matches!(u32::from(c), 0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xFF00..=0xFFEF)
    };
    match (before.chars().next_back(), next.chars().next()) {
        (None, _) | (_, None) => "",
        (Some(a), Some(b)) if unspaced(a) && unspaced(b) => "",
        _ => " ",
    }
}

/// OpenAI's `verbose_json`. What our recognisers do not say -- Whisper's tokens, how
/// likely it was that nobody spoke -- has the value that means nothing is wrong, since
/// a program may read it.
pub(crate) fn verbose(said: &[TimedText], language: Option<&str>, duration_ms: u64) -> Value {
    let seconds = |ms: u64| ms as f64 / 1000.0;
    let segments: Vec<Value> = said
        .iter()
        .enumerate()
        .map(|(id, piece)| {
            json!({
                "id": id,
                "seek": 0,
                "start": seconds(piece.start_ms),
                "end": seconds(piece.end_ms),
                "text": piece.text,
                "tokens": [],
                "temperature": 0.0,
                "avg_logprob": 0.0,
                "compression_ratio": 1.0,
                "no_speech_prob": 0.0,
            })
        })
        .collect();
    json!({
        "task": "transcribe",
        "language": language.unwrap_or(""),
        "duration": seconds(duration_ms),
        "text": text(said),
        "segments": segments,
    })
}

pub(crate) fn srt(said: &[TimedText]) -> String {
    let mut out = String::new();
    for (i, piece) in said.iter().enumerate() {
        let (from, to) = (at(piece.start_ms, ','), at(piece.end_ms, ','));
        out.push_str(&format!("{}\n{from} --> {to}\n{}\n\n", i + 1, one_line(&piece.text)));
    }
    out
}

pub(crate) fn vtt(said: &[TimedText]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for piece in said {
        let (from, to) = (at(piece.start_ms, '.'), at(piece.end_ms, '.'));
        // What a player would take for a tag.
        let text = one_line(&piece.text).replace('&', "&amp;").replace('<', "&lt;");
        out.push_str(&format!("{from} --> {to}\n{}\n\n", text.replace('>', "&gt;")));
    }
    out
}

fn at(ms: u64, point: char) -> String {
    let (hours, minutes, seconds) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    format!("{hours:02}:{minutes:02}:{seconds:02}{point}{:03}", ms % 1000)
}

/// A blank line would end the caption.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said() -> Vec<TimedText> {
        [(0, 1_500, "Good morning."), (3_723_004, 3_725_000, "A < B &\n\nso on.")]
            .map(|(start_ms, end_ms, text)| TimedText {
                start_ms,
                end_ms,
                text: text.into(),
                speaker: None,
            })
            .into()
    }

    #[test]
    fn captions_are_timed_as_each_kind_writes_it() {
        assert_eq!(
            srt(&said()),
            "1\n00:00:00,000 --> 00:00:01,500\nGood morning.\n\n\
             2\n01:02:03,004 --> 01:02:05,000\nA < B & so on.\n\n"
        );
        assert_eq!(
            vtt(&said()),
            "WEBVTT\n\n00:00:00.000 --> 00:00:01.500\nGood morning.\n\n\
             01:02:03.004 --> 01:02:05.000\nA &lt; B &amp; so on.\n\n"
        );
    }

    #[test]
    fn the_text_is_joined_as_its_writing_is() {
        let pieces = |texts: &[&str]| {
            let timed =
                |t: &&str| TimedText { start_ms: 0, end_ms: 0, text: t.to_string(), speaker: None };
            text(&texts.iter().map(timed).collect::<Vec<_>>())
        };
        assert_eq!(pieces(&["One.", " ", "Two."]), "One. Two.");
        assert_eq!(pieces(&["おはよう。", "元気?"]), "おはよう。元気?");
        assert_eq!(pieces(&["안녕하세요.", "반갑습니다."]), "안녕하세요. 반갑습니다.");
        assert_eq!(pieces(&[]), "");
    }

    #[test]
    fn the_long_form_has_seconds_and_every_field_a_program_may_read() {
        let verbose = verbose(&said(), Some("en"), 3_726_000);
        assert_eq!(verbose["duration"], 3726.0);
        assert_eq!(verbose["segments"][0]["end"], 1.5);
        assert_eq!(verbose["segments"][1]["id"], 1);
        assert_eq!(verbose["language"], "en");
        assert!(verbose["segments"][0]["tokens"].is_array());
    }
}
