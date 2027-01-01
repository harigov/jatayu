//! What is particular to the Cohere Transcribe 2.0 recognisers, which
//! [`super::on_llama`] runs: how they are asked, and how their answer is read.
//!
//! The model is an encoder and a decoder that looks at what the encoder made
//! of one clip, so a context holds one clip at a time and clips are never
//! heard together. The prompt is the one its own chat template writes: the
//! clip, then the tags that open a transcript, ask for punctuation and
//! capitals, ask for every word as it was said rather than tidied, and name
//! the language -- or say it is not known, which has the model find it. What
//! it answers is the words alone. It takes no words to expect.

use super::on_llama::Family;
use jatayu_core::speech::primary_language;

pub(super) const FAMILY: Family =
    Family { prompt, words, tokens_a_second, expects: 0, together: false };

/// The languages Cohere Transcribe 2.0 writes, by the BCP-47 code Settings
/// keeps, which is also how its tags spell them.
const LANGUAGES: &[&str] =
    &["ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh"];

/// The language `code` names as the model's tag spells it -- `en-IN` is `en`
/// -- or `None` for one it does not write, which it is then left to find.
fn tag(code: &str) -> Option<&'static str> {
    let primary = primary_language(code);
    LANGUAGES.iter().find(|known| **known == primary).copied()
}

fn prompt(marker: &str, language: Option<&str>, _expected: &str) -> String {
    let language = language.and_then(tag).unwrap_or("unklang");
    format!("{marker}<|startofcontext|><|startoftranscript|><|pnc|><|verbatim|><|{language}|>")
}

fn words(answer: &str, _language: Option<&str>) -> String {
    answer.trim().to_string()
}

/// More tokens a second than anybody says in `language`, and few enough that a
/// model stuck repeating itself stops soon: the scripts its vocabulary splits
/// finely, and a language it was not told, take several times what English
/// does.
fn tokens_a_second(language: Option<&str>) -> usize {
    match language.and_then(tag) {
        Some("de" | "en" | "es" | "fr" | "it" | "nl" | "pl" | "pt") => 10,
        _ => 24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_names_the_language_or_leaves_it_to_be_found() {
        let asked = |language| prompt("<m>", language, "People: Petra Shah.");
        let told = "<m><|startofcontext|><|startoftranscript|><|pnc|><|verbatim|><|en|>";
        assert_eq!(asked(Some("en-IN")), told);
        assert_eq!(asked(None), told.replace("|en|", "|unklang|"));
        assert_eq!(asked(Some("te")), asked(None), "Telugu is not one of its fourteen");
        assert_eq!(LANGUAGES.len(), 14);
    }

    #[test]
    fn the_words_are_the_whole_answer() {
        assert_eq!(words(" And so, my fellow Americans.", None), "And so, my fellow Americans.");
        assert_eq!(words("", Some("en")), "");
    }

    #[test]
    fn the_budget_grows_with_the_script() {
        assert_eq!(tokens_a_second(Some("en-GB")), 10);
        assert_eq!(tokens_a_second(Some("ja")), 24);
        assert_eq!(tokens_a_second(None), 24);
    }
}
