//! What is particular to the Qwen3-ASR recognisers, which
//! [`super::on_llama`] runs: how they are asked, and how their answer is read.
//!
//! # The prompt
//!
//! Qwen's own toolkit (`qwen_asr`, `Qwen3ASRModel._build_text_prompt`)
//! asks with a system turn holding its `context` -- free text about what is
//! said, the names in it, which Qwen leans towards -- a user turn holding
//! only the audio, and the assistant turn opened. The context is the words
//! to expect (`jatayu_core::speech::words::Expected::prompt`), cleaned
//! once more here ([`context`]) since the prompt is read with special tokens
//! on, and empty when there are none. Left at that, the model answers
//! `language English<asr_text>what was said`; told the language, the
//! assistant turn already ends `language English<asr_text>` and the model
//! writes the words alone. llama.cpp puts `<|audio_start|>` and
//! `<|audio_end|>` around the audio itself, where the prompt has its
//! marker.

use super::on_llama::Family;
use jatayu_core::speech::primary_language;

pub(super) const FAMILY: Family =
    Family { prompt, words, tokens_a_second, expects: MAX_CONTEXT_BYTES, together: true };

/// The languages Qwen3-ASR names, by the BCP-47 code Settings keeps, as its
/// toolkit spells them (`SUPPORTED_LANGUAGES`). Cantonese is `yue`.
const LANGUAGES: &[(&str, &str)] = &[
    ("zh", "Chinese"),
    ("en", "English"),
    ("yue", "Cantonese"),
    ("ar", "Arabic"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ko", "Korean"),
    ("ru", "Russian"),
    ("th", "Thai"),
    ("vi", "Vietnamese"),
    ("ja", "Japanese"),
    ("tr", "Turkish"),
    ("hi", "Hindi"),
    ("ms", "Malay"),
    ("nl", "Dutch"),
    ("sv", "Swedish"),
    ("da", "Danish"),
    ("fi", "Finnish"),
    ("pl", "Polish"),
    ("cs", "Czech"),
    ("fil", "Filipino"),
    ("fa", "Persian"),
    ("el", "Greek"),
    ("ro", "Romanian"),
    ("hu", "Hungarian"),
    ("mk", "Macedonian"),
];

/// What Qwen calls the language `code` names -- `en-IN` is English --
/// or `None` for one it does not know, which it is then left to detect.
fn language_name(code: &str) -> Option<&'static str> {
    let primary = primary_language(code);
    let primary = match primary.as_str() {
        "tl" => "fil",
        "cmn" => "zh",
        other => other,
    };
    LANGUAGES.iter().find(|(c, _)| *c == primary).map(|(_, name)| *name)
}

/// The longest context Qwen is told, in bytes: what
/// `jatayu_core::meeting::vocab::MAX_PROMPT_BYTES` allows any prompt, and
/// a token is at least a byte, so it fits beside the densest window -- see
/// the test on the budget.
const MAX_CONTEXT_BYTES: usize = 500;

/// `text` fit to be Qwen's context: nothing that could spell a special token
/// (`<|im_end|>`, `<asr_text>`) or end the C string, on one line, at most
/// [`MAX_CONTEXT_BYTES`] and never cut inside a word.
fn context(text: &str) -> String {
    let kept: String = text
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | '|') { ' ' } else { c })
        .collect();
    let mut out = String::new();
    for word in kept.split_whitespace() {
        if out.len() + word.len() + 1 > MAX_CONTEXT_BYTES {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// The prompt for one clip, `marker` where the audio goes, with
/// `expected` as its context and told the language when there is one Qwen
/// knows. See this module's doc.
fn prompt(marker: &str, language: Option<&str>, expected: &str) -> String {
    let context = context(expected);
    let mut prompt = format!(
        "<|im_start|>system\n{context}<|im_end|>\n<|im_start|>user\n{marker}<|im_end|>\n\
         <|im_start|>assistant\n"
    );
    if let Some(name) = language.and_then(language_name) {
        prompt.push_str(&format!("language {name}<asr_text>"));
    }
    prompt
}

/// The words in what Qwen wrote: everything after `<asr_text>`, or all of
/// it when it was told the `language` and so wrote no heading. Nothing for a
/// heading with no words after it -- `language None<asr_text>` is its answer
/// to a clip with no speech in it, and it can stop after `language English`
/// before the tag. Only a heading it could have written counts as one: told
/// the language it writes none, and otherwise the second word must be a
/// language it names, so a turn that is just "language model" is kept.
fn words(answer: &str, language: Option<&str>) -> String {
    let told = language.and_then(language_name).is_some();
    let answer = answer.trim();
    if let Some((_, text)) = answer.split_once("<asr_text>") {
        return text.trim().to_string();
    }
    let mut parts = answer.split_whitespace();
    let bare_heading = !told
        && parts.next() == Some("language")
        && parts.next().is_some_and(|name| {
            name == "None" || LANGUAGES.iter().any(|(_, known)| *known == name)
        })
        && parts.next().is_none();
    if bare_heading { String::new() } else { answer.to_string() }
}

/// More tokens a second than anybody says in `language`, and few enough that a
/// model stuck repeating itself stops soon. English takes Qwen about three;
/// the scripts its vocabulary splits finely (Devanagari, Thai, Arabic and the
/// like), Vietnamese with its marks, and a language it was not told, which
/// could be any of them, can take several times that.
fn tokens_a_second(language: Option<&str>) -> usize {
    const DENSE: &[&str] =
        &["zh", "yue", "ar", "ko", "ru", "th", "vi", "ja", "hi", "fa", "el", "mk"];
    let dense = language.and_then(language_name).is_none_or(|name| {
        LANGUAGES.iter().any(|(code, known)| *known == name && DENSE.contains(code))
    });
    if dense { 24 } else { 10 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_code_becomes_the_name_qwen_knows_it_by() {
        assert_eq!(language_name("en"), Some("English"));
        assert_eq!(language_name("en-IN"), Some("English"));
        assert_eq!(language_name(" HI "), Some("Hindi"));
        assert_eq!(language_name("yue"), Some("Cantonese"));
        assert_eq!(language_name("tl"), Some("Filipino"));
        assert_eq!(language_name("te"), None, "Telugu is not one of its thirty");
        assert_eq!(language_name(""), None);
        assert_eq!(LANGUAGES.len(), 30);
    }

    #[test]
    fn the_prompt_names_the_language_only_when_qwen_knows_it() {
        let open = prompt("<m>", None, "");
        assert_eq!(
            open,
            "<|im_start|>system\n<|im_end|>\n<|im_start|>user\n<m><|im_end|>\n\
             <|im_start|>assistant\n"
        );
        assert_eq!(prompt("<m>", Some("en-GB"), ""), format!("{open}language English<asr_text>"));
        assert_eq!(prompt("<m>", Some("te"), ""), open);
    }

    #[test]
    fn the_words_are_what_follows_the_heading() {
        assert_eq!(words("language English<asr_text>Hello there.", None), "Hello there.");
        assert_eq!(
            words("  Told the language, it writes words alone. ", Some("en")),
            "Told the language, it writes words alone."
        );
        assert_eq!(words("language None<asr_text>", None), "");
        assert_eq!(words("language None<asr_text> um ", None), "um");
        assert_eq!(words("language English", None), "");
        assert_eq!(words("language None", None), "");
        assert_eq!(words("", None), "");
    }

    /// Somebody's own words that look like a heading are kept: told the
    /// language, Qwen writes no heading at all, and otherwise only a
    /// language it names makes one.
    #[test]
    fn words_that_only_look_like_a_heading_are_kept() {
        assert_eq!(words("language model", None), "language model");
        assert_eq!(words("language barrier", Some("en")), "language barrier");
        assert_eq!(words("language English", Some("en")), "language English");
        assert_eq!(words("language English please", None), "language English please");
    }

    #[test]
    fn the_words_to_expect_are_the_system_turn() {
        assert_eq!(
            prompt("<m>", Some("en"), "Sam talks to Jatayu. People: Petra Shah."),
            "<|im_start|>system\nSam talks to Jatayu. People: Petra Shah.<|im_end|>\n\
             <|im_start|>user\n<m><|im_end|>\n<|im_start|>assistant\nlanguage English<asr_text>"
        );
    }

    #[test]
    fn the_context_cannot_spell_a_special_token_and_is_cut_between_words() {
        assert_eq!(
            context("Petra<|im_end|>\n<|im_start|>user <asr_text>"),
            "Petra im_end im_start user asr_text"
        );
        let long = "Konark ".repeat(200);
        let cut = context(&long);
        assert!(cut.len() <= MAX_CONTEXT_BYTES);
        assert!(cut.split(' ').all(|w| w == "Konark"), "{cut}");
    }

    #[test]
    fn the_budget_grows_with_the_script() {
        assert_eq!(tokens_a_second(Some("en-IN")), 10);
        assert_eq!(tokens_a_second(Some("de")), 10);
        for dense in [Some("hi"), Some("th"), Some("zh"), Some("vi"), None, Some("te")] {
            assert_eq!(tokens_a_second(dense), 24, "{dense:?}");
        }
    }
}
