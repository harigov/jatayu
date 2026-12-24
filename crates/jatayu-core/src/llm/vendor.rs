//! Whose address an address is.
//!
//! What a model's address wants -- which fields, which path, which header,
//! whose list of models -- is decided by its host. These are the hosts, and
//! how to read one out of an address, so that two places asking "is this
//! OpenRouter" read the same address the same way. Pictures are the one
//! exception, on purpose: `images::openai` takes an address with no scheme
//! for its host, which [`host`] does not.
//!
//! A company's own API is its exact host. A domain whose subdomains are the
//! same company's is asked about with [`on_domain`]. Which of the two a
//! caller means is its own to say: they are not the same question.

/// OpenAI's own API.
pub const OPENAI_HOST: &str = "api.openai.com";
/// The Gemini API.
pub const GOOGLE_HOST: &str = "generativelanguage.googleapis.com";
/// Anthropic's own API.
pub const ANTHROPIC_HOST: &str = "api.anthropic.com";
/// OpenRouter's, and the domain its subdomains are on.
pub const OPENROUTER_HOST: &str = "openrouter.ai";
/// The domain Alibaba's model endpoints are on.
pub const ALIBABA_DOMAIN: &str = "aliyuncs.com";

/// OpenAI's API, as a base URL and so as an endpoint a key is filed under:
/// what [`Provider::default_base_url`](super::Provider::default_base_url)
/// answers for OpenAI.
pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

/// The host of `url`, lower-cased; empty when it is not a URL.
///
/// Parsed rather than matched as text, so `openrouter.ai.evil.com` and
/// `evil.com/openrouter.ai` are not OpenRouter.
pub fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

/// Whether `host` is `domain` or a subdomain of it.
pub fn host_on_domain(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

/// Whether `url`'s host is `domain` or a subdomain of it.
pub fn on_domain(url: &str, domain: &str) -> bool {
    host_on_domain(&host(url), domain)
}

/// Whether `url` is OpenRouter's: the host `openrouter.ai`, or a subdomain
/// of it.
pub fn is_openrouter(url: &str) -> bool {
    on_domain(url.trim(), OPENROUTER_HOST)
}

/// Whether `url` is Anthropic's own API, not a gateway that serves a Claude
/// model.
pub fn is_anthropic(url: &str) -> bool {
    host(url) == ANTHROPIC_HOST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_read_from_the_address_and_nowhere_else_in_it() {
        assert_eq!(host("https://API.OpenAI.com/v1"), OPENAI_HOST);
        assert_eq!(host("https://evil.com/openrouter.ai"), "evil.com");
        assert_eq!(host("openrouter.ai"), "");
        assert_eq!(host(""), "");
    }

    #[test]
    fn a_domain_is_itself_and_its_subdomains() {
        assert!(host_on_domain("aliyuncs.com", ALIBABA_DOMAIN));
        assert!(on_domain("https://dashscope-intl.aliyuncs.com/v1", ALIBABA_DOMAIN));
        assert!(!host_on_domain("notopenrouter.ai", OPENROUTER_HOST));
        assert!(!host_on_domain("openrouter.ai.evil.com", OPENROUTER_HOST));
        assert!(!host_on_domain("", OPENROUTER_HOST));
    }

    #[test]
    fn anthropic_is_its_own_host_only() {
        assert!(is_anthropic("https://api.anthropic.com/v1"));
        assert!(!is_anthropic("https://eu.api.anthropic.com/v1"));
        assert!(!is_anthropic("https://gateway.example.com/anthropic"));
    }

    /// The hosts and the addresses keys are filed under say the same.
    #[test]
    fn the_hosts_are_the_addresses_hosts() {
        assert_eq!(host(OPENAI_BASE_URL), OPENAI_HOST);
        assert_eq!(host(crate::speech::GOOGLE_ENDPOINT), GOOGLE_HOST);
        assert_eq!(host(super::super::openrouter::BASE), OPENROUTER_HOST);
    }
}
