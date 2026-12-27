//! Where a card's requests go, and whether that takes a key.
//!
//! The speech, voice and picture cards each store their own choice of who
//! does the work, and each choice comes down to one of a few places. This is
//! those places, so the three cards cannot answer differently about the same
//! address. Nothing here is stored.

use crate::error::{Error, Result};
use crate::llm::{LLMProviderConfig, Provider, is_loopback};
use crate::speech::GOOGLE_ENDPOINT;

/// Where a card's requests go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach<'a> {
    /// Nowhere: this computer or this device does the work.
    Here,
    OpenAi,
    Google,
    /// A compatible server, at the base URL as it was typed.
    Server(&'a str),
}

impl<'a> Reach<'a> {
    /// The address, trailing slashes off -- and what its key is filed under.
    /// `None` for [`Here`](Self::Here), which is sent nothing, and for a
    /// server with no address.
    ///
    /// OpenAI's is [`Provider::default_base_url`] itself, not a copy of the
    /// string, so that a key is shared with the language models there.
    pub fn endpoint(self) -> Option<&'a str> {
        match self {
            Reach::Here => None,
            Reach::OpenAi => Some(Provider::OpenAi.default_base_url()),
            Reach::Google => Some(GOOGLE_ENDPOINT),
            Reach::Server(base_url) => {
                Some(base_url.trim_end_matches('/')).filter(|u| !u.is_empty())
            }
        }
    }

    /// A compatible server on this computer or the home network needs none,
    /// the same rule [`Provider::needs_key`] applies to the assistant.
    pub fn needs_key(self) -> bool {
        match self {
            Reach::Here => false,
            Reach::OpenAi | Reach::Google => true,
            Reach::Server(base_url) => Provider::OpenAi.needs_key(Some(base_url)),
        }
    }

    /// Whether anything leaves the machine.
    pub fn is_remote(self) -> bool {
        match self {
            Reach::Here => false,
            Reach::OpenAi | Reach::Google => true,
            Reach::Server(base_url) => !is_loopback(base_url),
        }
    }
}

/// A compatible server needs an address, and the same address rules a
/// language model's base URL has: http(s), one address, and no plain http
/// anywhere but this machine and the home network.
pub(crate) fn validate_server(base_url: &str) -> Result<()> {
    if base_url.trim().is_empty() {
        return Err(Error::Invalid("a compatible server needs an address".into()));
    }
    LLMProviderConfig { provider: Provider::OpenAi, base_url: Some(base_url.to_string()) }
        .validate()
}

#[cfg(test)]
mod tests {
    use crate::imagegen::{ImageGeneratorConfig, LocalImageModel};
    use crate::speech::{
        GOOGLE_ENDPOINT, LocalModel, LocalVoice, SynthesiserConfig, TranscriberConfig,
    };

    const OPENAI: &str = "https://api.openai.com/v1";

    /// Every compatible address that behaves differently: what is typed, what
    /// the endpoint is, whether it needs a key, and what saving it says.
    const SERVERS: &[(&str, Option<&str>, bool, Option<&str>)] = &[
        ("", None, true, Some("a compatible server needs an address")),
        ("  ", Some("  "), true, Some("a compatible server needs an address")),
        ("/", None, true, Some("the address must start with http:// or https://")),
        (
            "gateway.example.com/v1",
            Some("gateway.example.com/v1"),
            true,
            Some("the address must start with http:// or https://"),
        ),
        ("https://gateway.example.com/v1//", Some("https://gateway.example.com/v1"), true, None),
        (
            "http://gateway.example.com/v1",
            Some("http://gateway.example.com/v1"),
            true,
            Some(
                "use an https:// address. With http:// your API key is sent unencrypted, so that is \
                 only for a model on this computer or your home network",
            ),
        ),
        ("https://a b/v1", Some("https://a b/v1"), true, Some("the address can’t contain spaces")),
        ("http://localhost:1234/v1/", Some("http://localhost:1234/v1"), false, None),
        ("http://127.0.0.1:8000", Some("http://127.0.0.1:8000"), false, None),
    ];

    fn said(result: crate::error::Result<()>) -> Option<String> {
        match result {
            Ok(()) => None,
            Err(crate::error::Error::Invalid(words)) => Some(words),
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn the_speech_card_s_answers() {
        type T = TranscriberConfig;
        let fixed = [
            (T::Local { model: LocalModel::ParakeetV3 }, None, false),
            (T::Builtin, None, false),
            (T::OpenAi { model: "m".into() }, Some(OPENAI), true),
            (T::Google { model: "m".into() }, Some(GOOGLE_ENDPOINT), true),
        ];
        for (card, endpoint, remote) in fixed {
            assert_eq!(card.endpoint(), endpoint, "{card:?}");
            assert_eq!(card.needs_key(), remote, "{card:?}");
            assert_eq!(card.is_remote(), remote, "{card:?}");
            assert_eq!(said(card.validate()), None, "{card:?}");
        }
        for card in [T::OpenAi { model: " ".into() }, T::Google { model: String::new() }] {
            assert_eq!(said(card.validate()).as_deref(), Some("a model name is required"));
        }
        for &(url, endpoint, remote, refusal) in SERVERS {
            let card = T::Compatible { base_url: url.into(), model: "m".into() };
            assert_eq!(card.endpoint(), endpoint, "{url:?}");
            assert_eq!(card.needs_key(), remote, "{url:?}");
            assert_eq!(card.is_remote(), remote, "{url:?}");
            assert_eq!(said(card.validate()).as_deref(), refusal, "{url:?}");
            // The address is looked at before the model.
            let unnamed = T::Compatible { base_url: url.into(), model: " ".into() };
            let want = refusal.or(Some("a model name is required"));
            assert_eq!(said(unnamed.validate()).as_deref(), want, "{url:?}");
        }
    }

    #[test]
    fn the_voice_card_s_answers() {
        type S = SynthesiserConfig;
        let (m, v) = (|| "m".to_string(), || "v".to_string());
        let fixed = [
            (S::Local { voice: LocalVoice::Phonon, speaker: 0 }, None, false),
            (S::Builtin { voice: None }, None, false),
            (S::OpenAi { model: m(), voice: v() }, Some(OPENAI), true),
            (S::Google { model: m(), voice: v() }, Some(GOOGLE_ENDPOINT), true),
        ];
        for (card, endpoint, remote) in fixed {
            assert_eq!(card.endpoint(), endpoint, "{card:?}");
            assert_eq!(card.needs_key(), remote, "{card:?}");
            assert_eq!(card.is_remote(), remote, "{card:?}");
            assert_eq!(said(card.validate()), None, "{card:?}");
        }
        let speakers = LocalVoice::Phonon.speakers();
        let beyond = S::Local { voice: LocalVoice::Phonon, speaker: speakers };
        assert_eq!(said(beyond.validate()), Some(format!("this voice has {speakers} speakers")));
        for card in [
            S::OpenAi { model: " ".into(), voice: String::new() },
            S::Google { model: String::new(), voice: v() },
        ] {
            assert_eq!(said(card.validate()).as_deref(), Some("a model name is required"));
        }
        let mute = S::OpenAi { model: m(), voice: " ".into() };
        assert_eq!(said(mute.validate()).as_deref(), Some("a voice name is required"));
        for &(url, endpoint, remote, refusal) in SERVERS {
            let card = S::Compatible { base_url: url.into(), model: m(), voice: v() };
            assert_eq!(card.endpoint(), endpoint, "{url:?}");
            assert_eq!(card.needs_key(), remote, "{url:?}");
            assert_eq!(card.is_remote(), remote, "{url:?}");
            assert_eq!(said(card.validate()).as_deref(), refusal, "{url:?}");
            let unnamed = S::Compatible { base_url: url.into(), model: " ".into(), voice: v() };
            let want = refusal.or(Some("a model name is required"));
            assert_eq!(said(unnamed.validate()).as_deref(), want, "{url:?}");
        }
    }

    #[test]
    fn the_picture_card_s_answers() {
        type I = ImageGeneratorConfig;
        let fixed = [
            (I::Local { model: LocalImageModel::Flux2KleinQ4 }, None, false),
            (I::OpenAi { model: "m".into() }, Some(OPENAI), true),
            (I::Google { model: "m".into() }, Some(GOOGLE_ENDPOINT), true),
        ];
        for (card, endpoint, remote) in fixed {
            assert_eq!(card.endpoint(), endpoint, "{card:?}");
            assert_eq!(card.needs_key(), remote, "{card:?}");
            assert_eq!(said(card.validate()), None, "{card:?}");
        }
        for card in [I::OpenAi { model: " ".into() }, I::Google { model: String::new() }] {
            assert_eq!(said(card.validate()).as_deref(), Some("a model name is required"));
        }
        for &(url, endpoint, remote, refusal) in SERVERS {
            let card = I::Compatible { base_url: url.into(), model: "m".into() };
            assert_eq!(card.endpoint(), endpoint, "{url:?}");
            assert_eq!(card.needs_key(), remote, "{url:?}");
            assert_eq!(said(card.validate()).as_deref(), refusal, "{url:?}");
            let unnamed = I::Compatible { base_url: url.into(), model: " ".into() };
            let want = refusal.or(Some("a model name is required"));
            assert_eq!(said(unnamed.validate()).as_deref(), want, "{url:?}");
        }
    }
}
