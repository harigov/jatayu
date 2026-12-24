//! A provider's refusal, in words for a person.

use super::OPENROUTER_OUT_OF_CREDIT;
use jatayu_core::llm::LLMModelConfig;

/// For a provider that says the account behind the key has nothing left.
const OUT_OF_CREDIT: &str = "Your AI provider says this account is out of credit. Add credit \
                             there, then try again.";

/// Turn a provider's error into something worth showing a person.
///
/// The raw text is a transport error or a JSON body, and the three failures
/// that actually happen -- a wrong key, a wrong model name, nothing
/// listening -- all have an answer the person can act on. Shared by the
/// assistant and the quick model, which reach the same providers and fail
/// the same ways. Where the model that failed is at hand, use
/// [`friendly_for`], which can also say when its reasoning effort was refused.
pub fn friendly(raw: &str) -> String {
    // First: the sentence for a month's share used up is already written for
    // a person, and says nothing that the cases below would mistake for a
    // wrong key or a missing model.
    if let Some(sentence) = jatayu_core::usage::plain_from_text(raw) {
        return sentence.to_string();
    }
    let lower = raw.to_lowercase();
    if lower.contains("401") || lower.contains("unauthorized") || lower.contains("invalid_api_key")
    {
        return "The API key was refused. Check it in Settings → Models.".into();
    }
    // OpenRouter's own words for a 402 carry its address, which is how it is
    // told from another provider's.
    if lower.contains("402") && lower.contains("openrouter") {
        return OPENROUTER_OUT_OF_CREDIT.into();
    }
    // OpenAI says a brand-new or empty account is out of quota as a 429, which
    // would otherwise read as "try again shortly" and never come right.
    if ["insufficient_quota", "exceeded your current quota", "credit balance is too low"]
        .iter()
        .any(|said| lower.contains(said))
    {
        return OUT_OF_CREDIT.into();
    }
    if lower.contains("404") || lower.contains("model_not_found") {
        return "That provider doesn’t have this model. Check its name in Settings → Models."
            .into();
    }
    if lower.contains("connection refused") || lower.contains("dns") || lower.contains("connect") {
        return "Can’t reach the model. If it runs on this computer, check it’s started. \
                Otherwise check its address in Settings → Models."
            .into();
    }
    if lower.contains("429") || lower.contains("rate limit") {
        return "Your AI provider is limiting requests. Try again shortly.".into();
    }
    raw.to_string()
}

/// [`friendly`], for an error from asking `model` -- which can also tell a
/// refused reasoning effort from the rest.
pub fn friendly_for(raw: &str, model: &LLMModelConfig) -> String {
    refused_effort(raw, model).unwrap_or_else(|| friendly(raw))
}

/// The sentence for a provider refusing `model`'s reasoning effort, if that
/// is what `raw` is.
///
/// Only when an effort was sent: an error that merely mentions the parameter
/// -- a model whose own default effort clashes with something else -- must
/// not send somebody to change a setting they never touched. Checked ahead
/// of [`friendly`]'s cases because the refusal is a 400 that can name the
/// model too, and "check the model name" would send them to the wrong field.
/// OpenAI and OpenRouter name the parameter; Ollama says the model cannot
/// think, or that the level is not one it knows.
pub fn refused_effort(raw: &str, model: &LLMModelConfig) -> Option<String> {
    model.reasoning_effort?;
    refuses_effort(raw).then(|| {
        "That model does not take the reasoning effort you have set. \
         Choose another, or the provider’s default, in Settings → Models."
            .into()
    })
}

/// Whether `raw`, a provider's own words, refuses a reasoning effort: OpenAI
/// and OpenRouter name the parameter; Ollama says the model cannot think, or
/// that the level is not one it knows. Read by [`refused_effort`], and by a
/// turn that asked for more thinking than its tier sets, which then asks
/// again at the tier's own (see `agent::stream`).
pub fn refuses_effort(raw: &str) -> bool {
    let lower = raw.to_lowercase();
    [
        "reasoning_effort",
        "reasoning.effort",
        "does not support thinking",
        "invalid reasoning",
        "invalid think value",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

/// The sentence for a provider refusing the pictures a turn sent `model`, if
/// that is what `raw` is.
///
/// Only asked about a turn that did send one, so an error that merely
/// mentions images cannot send somebody looking for a setting that is fine.
/// Every provider words it differently: OpenAI says `image_url` is only for
/// certain models, OpenRouter that no endpoint takes image input, LM Studio
/// and Ollama that the model does not support images, vLLM that it is not a
/// multimodal model.
///
/// Some local servers say nothing at all and drop the picture, and the
/// model then answers as though it had not been sent. Nothing here can
/// tell that apart from an answer.
pub fn refused_pictures(raw: &str, model: &LLMModelConfig) -> Option<String> {
    let lower = raw.to_lowercase();
    let refused = [
        "image_url",
        "image input",
        "support image",
        "supports image",
        "multimodal",
        "multi-modal",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
        // A whole word only: "provisioned throughput exceeded" holds "vision".
        || lower.split(|c: char| !c.is_alphanumeric()).any(|word| word == "vision");
    refused.then(|| {
        format!(
            "The model Jatayu chats with ({}) can’t look at pictures. Choose one that can \
             for Everyday in Settings → Models, or send the message without them.",
            model.model
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::llm::ReasoningEffort;

    fn thinking(effort: Option<ReasoningEffort>) -> LLMModelConfig {
        LLMModelConfig { reasoning_effort: effort, ..LLMModelConfig::assistant() }
    }

    #[test]
    fn a_402_from_openrouter_says_the_credit_has_run_out() {
        let raw = "Invalid status code 402 Payment Required: Insufficient credits. \
                   Add more using https://openrouter.ai/settings/credits";
        assert_eq!(friendly(raw), OPENROUTER_OUT_OF_CREDIT);
        assert!(friendly("status 402 from api.example.com").contains("402"));
    }

    #[test]
    fn an_empty_account_is_not_told_to_try_again_shortly() {
        let openai = "Invalid status code 429 Too Many Requests: You exceeded your current \
                      quota, please check your plan and billing details. insufficient_quota";
        assert_eq!(friendly(openai), OUT_OF_CREDIT);
        let anthropic = "Invalid status code 400: Your credit balance is too low to access the \
                         Anthropic API.";
        assert_eq!(friendly(anthropic), OUT_OF_CREDIT);
        assert!(friendly("Invalid status code 429: slow down").contains("limiting requests"));
    }

    #[test]
    fn a_refused_effort_points_at_the_effort_not_the_model_name() {
        let set = thinking(Some(ReasoningEffort::High));
        for raw in [
            // OpenAI, on a level the model does not take.
            "CompletionError: ProviderError: 400 Unsupported value: 'reasoning_effort' does \
             not support 'none' with this model. Supported values are: 'low', 'medium', and \
             'high'.",
            // Ollama, on a model without thinking.
            r#"400 {"error":"\"llama3:latest\" does not support thinking"}"#,
            // Ollama, on a level it does not know.
            r#"400 {"error":"invalid reasoning value: 'max'"}"#,
        ] {
            let said = friendly_for(raw, &set);
            assert!(said.contains("reasoning effort"), "{raw} -> {said}");
        }
        assert!(friendly_for("404 model_not_found", &set).contains("doesn’t have this model"));
    }

    #[test]
    fn a_model_that_cannot_see_is_named_when_it_refuses_a_picture() {
        let model = LLMModelConfig { model: "llama3:8b".into(), ..LLMModelConfig::assistant() };
        for raw in [
            // OpenAI, on a model without vision.
            "CompletionError: ProviderError: 400 Invalid content type. image_url is only \
             supported by certain models.",
            // OpenRouter, with no endpoint for the model that takes pictures.
            r#"404 {"error":{"message":"No endpoints found that support image input"}}"#,
            // LM Studio.
            r#"400 {"error":"Model does not support images. Please use a model that does."}"#,
            // vLLM.
            "400 llama3 is not a multimodal model",
        ] {
            let said = refused_pictures(raw, &model).unwrap_or_else(|| panic!("{raw}"));
            assert!(said.contains("llama3:8b") && said.contains("pictures"), "{said}");
        }
        assert_eq!(refused_pictures("401 invalid_api_key", &model), None);
        // "vision" inside another word is not a refusal.
        assert_eq!(refused_pictures("429 provisioned throughput exceeded", &model), None);
        assert!(refused_pictures("400 this model has no vision.", &model).is_some());
    }

    #[test]
    fn an_effort_nobody_set_is_never_blamed() {
        let raw = "400 Unsupported parameter: 'temperature' is not supported with \
                   reasoning_effort 'medium' on this model.";
        assert_eq!(friendly_for(raw, &thinking(None)), raw, "passed through as it came");
        assert!(friendly_for(raw, &thinking(Some(ReasoningEffort::Low))).contains("Settings"));
    }
}
