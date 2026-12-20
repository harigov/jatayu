//! OpenRouter: one account for every model, and never to a provider that
//! keeps or trains on what it is sent.
//!
//! Everything this application sends to `openrouter.ai` carries
//! `"provider": {"data_collection": "deny"}`, which OpenRouter defines as
//! "use only providers which do not collect user data". [`keep_private`] is
//! the one function that writes it, and the service calls it on every JSON
//! body whose address [`is_openrouter`]. There is no switch to turn it off.
//!
//! The same promise is why the models offered from OpenRouter never include
//! a variant ending `:free` -- providers pay for those with the data -- or
//! `:batch`: see [`offered`]. And [`PRESETS`] is what each tier is filled
//! with, the first one a list has, when somebody connects in one tap.

use serde_json::{Value, json};

/// OpenRouter's API, as a base URL and so as an endpoint a key is filed
/// under.
pub const BASE: &str = "https://openrouter.ai/api/v1";

/// Whether `url` is OpenRouter's: the host `openrouter.ai`, or a subdomain
/// of it.
///
/// Parsed rather than matched as text, so `openrouter.ai.evil.com` and
/// `evil.com/openrouter.ai` are not OpenRouter.
pub fn is_openrouter(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url.trim()) else { return false };
    let Some(host) = parsed.host_str() else { return false };
    let host = host.to_ascii_lowercase();
    host == "openrouter.ai" || host.ends_with(".openrouter.ai")
}

/// Ask OpenRouter to route this request only to providers that do not
/// collect what they are sent.
///
/// Sets `provider.data_collection` to `"deny"`, making `provider` when the
/// body has none and overriding an `"allow"` that anything else put there.
/// Every other key under `provider` (an `order`, an `only`) is kept. A body
/// that is not a JSON object is left alone.
pub fn keep_private(body: &mut Value) {
    let Some(map) = body.as_object_mut() else { return };
    let provider = map.entry("provider").or_insert_with(|| json!({}));
    if !provider.is_object() {
        *provider = json!({});
    }
    if let Some(provider) = provider.as_object_mut() {
        provider.insert("data_collection".into(), Value::String("deny".into()));
    }
}

/// Whether Jatayu may offer or use the model `id` from OpenRouter.
///
/// Not a `:free` variant, which providers pay for with the data they are
/// sent, and not a `:batch` one, which is queued at the provider where this
/// application cannot say what is kept.
pub fn offered(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    !(id.ends_with(":free") || id.ends_with(":batch"))
}

/// Which of the cards a one-tap connection fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Large,
    Medium,
    Small,
    /// The picture model.
    Pictures,
}

impl Tier {
    /// Every tier a connection fills, in the order it fills them.
    pub const ALL: [Tier; 4] = [Tier::Large, Tier::Medium, Tier::Small, Tier::Pictures];

    /// What the interface calls it, as it is spelt on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Tier::Large => "large",
            Tier::Medium => "medium",
            Tier::Small => "small",
            Tier::Pictures => "pictures",
        }
    }
}

/// The models a tier is filled with, best first.
#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub tier: Tier,
    pub ids: &'static [&'static str],
}

/// The presets: for each tier the first one in the list is used.
pub const PRESETS: &[Preset] = &[
    Preset {
        tier: Tier::Large,
        ids: &["anthropic/claude-opus-5.5", "openai/gpt-6.2-sol", "google/gemini-4-neon"],
    },
    Preset {
        tier: Tier::Medium,
        ids: &["anthropic/claude-sonnet-5.5", "google/gemini-4-hydrogen", "openai/gpt-6.1-terra"],
    },
    Preset {
        tier: Tier::Small,
        ids: &[
            "anthropic/claude-haiku-5.5",
            "openai/gpt-6-luna",
            "deepseek/deepseek-v4.1-flash-1214",
        ],
    },
    Preset { tier: Tier::Pictures, ids: &["google/gemini-nano-banana-3"] },
];

/// The first preset id for `tier` that is among `available`, spelt as the
/// preset spells it.
pub fn pick<'a>(tier: Tier, available: &[&'a str]) -> Option<&'a str> {
    let preset = PRESETS.iter().find(|p| p.tier == tier)?;
    preset
        .ids
        .iter()
        .find_map(|want| available.iter().copied().find(|have| have == want))
        .filter(|id| offered(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_openrouter_and_its_subdomains_are_openrouter() {
        assert!(is_openrouter("https://openrouter.ai/api/v1"));
        assert!(is_openrouter("https://OpenRouter.ai/api/v1/chat/completions"));
        assert!(is_openrouter("https://eu.openrouter.ai/api/v1"));
        assert!(!is_openrouter("https://openrouter.ai.evil.com/api/v1"));
        assert!(!is_openrouter("https://notopenrouter.ai/v1"));
        assert!(!is_openrouter("https://evil.com/openrouter.ai"));
        assert!(!is_openrouter("https://api.openai.com/v1"));
        assert!(!is_openrouter("openrouter.ai"));
        assert!(!is_openrouter(""));
    }

    #[test]
    fn a_body_is_made_private_whatever_it_said_before() {
        let mut bare = json!({ "model": "x" });
        keep_private(&mut bare);
        assert_eq!(bare["provider"]["data_collection"], "deny");
        assert_eq!(bare["model"], "x");

        let mut allowed = json!({ "provider": { "data_collection": "allow", "order": ["a"] } });
        keep_private(&mut allowed);
        assert_eq!(allowed["provider"]["data_collection"], "deny");
        assert_eq!(allowed["provider"]["order"], json!(["a"]), "other keys are kept");

        let mut odd = json!({ "provider": "x" });
        keep_private(&mut odd);
        assert_eq!(odd["provider"], json!({ "data_collection": "deny" }));
    }

    #[test]
    fn a_body_that_is_not_an_object_is_left_alone() {
        for mut body in [json!([1, 2]), json!("text"), Value::Null] {
            let before = body.clone();
            keep_private(&mut body);
            assert_eq!(body, before);
        }
    }

    #[test]
    fn free_and_batch_variants_are_not_offered() {
        assert!(offered("anthropic/claude-sonnet-5.5"));
        assert!(!offered("meta-llama/llama-4:free"));
        assert!(!offered("openai/gpt-6.1-terra:batch"));
        assert!(!offered("Some/Model:FREE"));
        assert!(offered("some/free-model"));
    }

    #[test]
    fn the_first_preset_that_is_listed_wins() {
        let available = ["openai/gpt-6.2-sol", "google/gemini-4-neon", "x/other"];
        assert_eq!(pick(Tier::Large, &available), Some("openai/gpt-6.2-sol"));
        let all = ["anthropic/claude-opus-5.5", "openai/gpt-6.2-sol"];
        assert_eq!(pick(Tier::Large, &all), Some("anthropic/claude-opus-5.5"));
        assert_eq!(pick(Tier::Pictures, &available), None);
        assert_eq!(
            pick(Tier::Small, &["deepseek/deepseek-v4.1-flash-1214"]),
            Some("deepseek/deepseek-v4.1-flash-1214")
        );
    }
}
