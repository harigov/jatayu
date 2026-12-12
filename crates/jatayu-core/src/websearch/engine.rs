//! Which engine a plain web search asks: DuckDuckGo, Brave Search or Exa.
//!
//! Every other [`Source`](super::Source) is a catalogue that answers anybody.
//! The open web is the one that does not. DuckDuckGo sells no search API, so
//! what is read there is its results page, and it may turn a program away
//! whenever it likes -- see [`is_challenge`](super::is_challenge). Brave and
//! Exa do sell one, and both give away enough searches a month for one
//! person, in return for a key.
//!
//! So DuckDuckGo stays what a vault starts with, because it works on the
//! first run with nothing set up, and the other two are there for whoever
//! wants a search that is meant to be asked by a program. The choice and the
//! keys are one sealed record, [`WebSearchSetup`], because neither means
//! anything without the other.
//!
//! As everywhere in this module, nothing here opens a connection: an engine
//! builds its request and reads its reply, and whoever has a socket does the
//! rest. A request never carries the key, only the name of the header it goes
//! in, so that a request can be printed in a log or a failing test.

use super::{SearchRequest, SearchResult, Source, decode_entities, encode, http_url, strip_tags};
use crate::error::{Error, Result};
use crate::text::{one_line, one_line_ellipsized};
use serde_json::{Value, json};

/// `record_secrets.owner_kind` of the vault's [`WebSearchSetup`]. Pinned, as
/// every owner is: a different name would be a different secret.
pub const WEB_SEARCH_OWNER_KIND: &str = "web-search";
pub const WEB_SEARCH_OWNER_ID: &str = "vault";

/// The longest a key may be. Both engines' are well under a hundred.
pub const MAX_KEY_CHARS: usize = 200;

/// The most Brave takes in one query. Past either it refuses the search,
/// where the first seventy-five words of a long one would have found the page.
const BRAVE_MAX_CHARS: usize = 600;
const BRAVE_MAX_WORDS: usize = 75;
/// The most results Brave gives in one answer.
const BRAVE_MAX_RESULTS: u32 = 20;
/// The most asked of Exa, which charges one price for up to ten and then for
/// each one more.
const EXA_MAX_RESULTS: u32 = 10;
/// How much of a page Exa is asked to quote, and the longest blurb kept from
/// either engine: about what DuckDuckGo shows under a title, and some more.
const SNIPPET_CHARS: usize = 500;

/// Who answers a plain web search.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// Its results page, read as a browser would see it. No key.
    #[default]
    DuckDuckGo,
    /// Brave's own index, over its API.
    Brave,
    /// Exa's, over its API.
    Exa,
}

impl Engine {
    pub const ALL: [Engine; 3] = [Engine::DuckDuckGo, Engine::Brave, Engine::Exa];

    /// What it is called in a sentence.
    pub fn label(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Brave => "Brave Search",
            Engine::Exa => "Exa",
        }
    }

    pub fn needs_key(self) -> bool {
        !matches!(self, Engine::DuckDuckGo)
    }

    /// The request for `req`, or `None` from DuckDuckGo, whose request is
    /// [`Source::Web`]'s own.
    pub fn request(self, req: &SearchRequest) -> Result<Option<EngineRequest>> {
        let query = req.query.trim();
        if query.is_empty() {
            return Err(Error::Invalid("a search needs something to search for".into()));
        }
        Ok(match self {
            Engine::DuckDuckGo => None,
            Engine::Brave => Some(EngineRequest {
                // Web results alone: the rest of an answer (news, videos, a
                // box of facts) is nothing this reads. Undecorated, because
                // otherwise every word that matched arrives in `<strong>`.
                url: format!(
                    "https://api.search.brave.com/res/v1/web/search?q={}&count={}\
                     &result_filter=web&text_decorations=false",
                    encode(&shortened(query)),
                    req.limit.clamp(1, BRAVE_MAX_RESULTS),
                ),
                key_header: "X-Subscription-Token",
                body: None,
            }),
            Engine::Exa => Some(EngineRequest {
                url: "https://api.exa.ai/search".into(),
                key_header: "x-api-key",
                // Without `contents` a result is a title and an address, and
                // an assistant choosing which page to read has nothing to
                // choose by.
                body: Some(
                    json!({
                        "query": query,
                        "type": "auto",
                        "numResults": req.limit.clamp(1, EXA_MAX_RESULTS),
                        "contents": { "highlights": { "maxCharacters": SNIPPET_CHARS } },
                    })
                    .to_string(),
                ),
            }),
        })
    }

    /// Turn a reply into results, best first.
    pub fn parse(self, body: &str) -> Result<Vec<SearchResult>> {
        match self {
            Engine::DuckDuckGo => Source::Web.parse(body),
            Engine::Brave => parse_brave(body),
            Engine::Exa => parse_exa(body),
        }
    }

    /// What a refusal means, in a sentence for the person whose key it is.
    ///
    /// Read from the status and from the engine's own code for it, never
    /// quoting the rest of the reply: an engine may repeat the query in it,
    /// or the key.
    pub fn refusal(self, status: u16, body: &str) -> String {
        let who = self.label();
        match (status, refusal_code(body).as_str()) {
            // Brave answers a key it does not know with 422, which is
            // otherwise a search it could not read. Not 403, which neither
            // says of a key and a proxy or a firewall on the way does: a key
            // that works would be thrown away for it.
            (401, _) | (_, "SUBSCRIPTION_TOKEN_INVALID" | "INVALID_API_KEY") => {
                format!("{who} refused the key. Check it in {WHERE}.")
            }
            (404, "SUBSCRIPTION_NOT_FOUND") => {
                format!("{who} has no plan for that key. Choose one on its site first.")
            }
            (402, _) | (429, "QUOTA_LIMITED") => {
                format!("{who} has no searches left for that key.")
            }
            (429, _) => format!("{who} asked us to slow down. Try again in a minute."),
            (500..=599, _) => format!("{who} is having trouble ({status})."),
            _ => format!("{who} could not answer that search ({status})."),
        }
    }
}

/// Where the choice and the keys are set, for a message that sends somebody
/// there.
pub const WHERE: &str = "Settings \u{2192} Assistant \u{2192} Web and computer";

/// A search, ready for anything that can make a request. The key is not in
/// it: `key_header` says where it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineRequest {
    pub url: String,
    pub key_header: &'static str,
    /// JSON to POST, or `None` for a GET.
    pub body: Option<String>,
}

// ── The choice and the keys ──────────────────────────────────────────────

/// The engine a vault searches with and the keys it has, as they are sealed.
///
/// `Debug` is written by hand so that a key never reaches a log, a panic
/// message or a crash report.
#[derive(Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebSearchSetup {
    /// One this build does not know reads as DuckDuckGo: see [`known_engine`].
    #[serde(deserialize_with = "known_engine")]
    pub engine: Engine,
    pub brave_key: String,
    pub exa_key: String,
}

/// An engine as it was sealed, or DuckDuckGo for one this build has never
/// heard of.
///
/// A newer build may have more of them. Refusing its name would refuse the
/// whole record, and with it the keys, which are good whatever the engine.
fn known_engine<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Engine, D::Error> {
    let raw = <Value as serde::Deserialize>::deserialize(d)?;
    Ok(serde_json::from_value(raw).unwrap_or_default())
}

impl std::fmt::Debug for WebSearchSetup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let set = |key: &str| if key.is_empty() { "unset" } else { "set" };
        f.debug_struct("WebSearchSetup")
            .field("engine", &self.engine)
            .field("brave_key", &set(&self.brave_key))
            .field("exa_key", &set(&self.exa_key))
            .finish()
    }
}

impl WebSearchSetup {
    /// The key `engine` is asked with. `None` when it has none, or wants none.
    pub fn key(&self, engine: Engine) -> Option<&str> {
        let key = match engine {
            Engine::DuckDuckGo => "",
            Engine::Brave => self.brave_key.as_str(),
            Engine::Exa => self.exa_key.as_str(),
        };
        Some(key).filter(|k| !k.is_empty())
    }

    /// This, with `change` made to it, or why it cannot be.
    ///
    /// Forgetting the key of the engine in use goes back to DuckDuckGo rather
    /// than being refused: somebody taking a key out means for it to be gone.
    pub fn changed(mut self, change: &WebSearchChange) -> Result<Self> {
        if let Some(key) = &change.brave_key {
            self.brave_key = checked(key, Engine::Brave)?;
        }
        if let Some(key) = &change.exa_key {
            self.exa_key = checked(key, Engine::Exa)?;
        }
        match change.engine {
            Some(engine) if engine.needs_key() && self.key(engine).is_none() => {
                return Err(Error::Invalid(format!("{} needs a key first", engine.label())));
            }
            Some(engine) => self.engine = engine,
            None if self.engine.needs_key() && self.key(self.engine).is_none() => {
                self.engine = Engine::DuckDuckGo;
            }
            None => {}
        }
        Ok(self)
    }

    /// What the interface may know of it.
    pub fn info(&self) -> WebSearchInfo {
        WebSearchInfo {
            engine: self.engine,
            brave_key_set: !self.brave_key.is_empty(),
            brave_key_hint: hint(&self.brave_key),
            exa_key_set: !self.exa_key.is_empty(),
            exa_key_hint: hint(&self.exa_key),
        }
    }
}

/// What to change in a [`WebSearchSetup`]. What is left out stays as it is,
/// so a window that was never told a key cannot wipe it by saving; an empty
/// key is one to forget.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct WebSearchChange {
    pub engine: Option<Engine>,
    pub brave_key: Option<String>,
    pub exa_key: Option<String>,
}

/// A [`WebSearchSetup`] without its secrets: which engine, whether each key is
/// set, and its last four characters. Never a key.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WebSearchInfo {
    pub engine: Engine,
    pub brave_key_set: bool,
    pub brave_key_hint: String,
    pub exa_key_set: bool,
    pub exa_key_hint: String,
}

/// A key as it is kept: trimmed, and something that can go in a header.
/// Empty stays empty.
fn checked(key: &str, engine: Engine) -> Result<String> {
    let key = key.trim();
    if key.len() > MAX_KEY_CHARS || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(Error::Invalid(format!("that is not a key for {}", engine.label())));
    }
    Ok(key.to_string())
}

/// The last four characters of a key, for telling keys apart -- or nothing
/// for one so short that four characters would be much of it.
fn hint(key: &str) -> String {
    // ASCII, by `checked`; `get` rather than a slice in case it is not.
    if key.len() <= 8 {
        return String::new();
    }
    key.get(key.len() - 4..).unwrap_or_default().to_string()
}

// ── Reading the replies ──────────────────────────────────────────────────

/// `query` in as many words and characters as Brave takes.
fn shortened(query: &str) -> String {
    let words: Vec<&str> = query.split_whitespace().take(BRAVE_MAX_WORDS).collect();
    words.join(" ").chars().take(BRAVE_MAX_CHARS).collect()
}

fn parse_brave(body: &str) -> Result<Vec<SearchResult>> {
    let reply: Value = serde_json::from_str(body)?;
    // No `web` at all is a search that found nothing: the filter asks for
    // nothing else.
    Ok(results(&reply["web"]["results"], |hit| {
        // Both are written for a page, so an ampersand is `&amp;`. The tags
        // are asked to stay away and are taken out in case one does not.
        let plain = |field: &str| decode_entities(&strip_tags(text(hit, field)));
        (plain("title"), plain("description"))
    }))
}

fn parse_exa(body: &str) -> Result<Vec<SearchResult>> {
    let reply: Value = serde_json::from_str(body)?;
    if !reply["results"].is_array() {
        return Err(Error::Invalid("the answer had no list of results in it".into()));
    }
    Ok(results(&reply["results"], |hit| {
        let quoted: Vec<&str> = hit["highlights"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|words| !words.is_empty())
            .collect();
        (text(hit, "title").to_string(), quoted.join(" \u{2026} "))
    }))
}

fn text<'a>(hit: &'a Value, field: &str) -> &'a str {
    hit[field].as_str().unwrap_or_default()
}

/// Each hit that has an address to go to, in the one shape. `words` reads its
/// title and its blurb.
///
/// [`Source::Web`]'s results whoever found them: what happens when one is
/// picked -- its page is read for what it says about itself -- is the same.
fn results(hits: &Value, words: impl Fn(&Value) -> (String, String)) -> Vec<SearchResult> {
    let hits = hits.as_array().into_iter().flatten();
    hits.filter_map(|hit| {
        let url = http_url(text(hit, "url")).ok()?;
        let (title, summary) = words(hit);
        let title = one_line(&title);
        Some(SearchResult {
            // A page with no name is still a page that was found.
            title: if title.is_empty() { url.clone() } else { title },
            summary: one_line_ellipsized(&summary, SNIPPET_CHARS),
            url,
            source: Source::Web.slug().to_string(),
            ..Default::default()
        })
    })
    .collect()
}

/// The engine's own word for what went wrong: Brave's `error.code`, Exa's
/// `tag`. Empty when the reply is not one of theirs.
fn refusal_code(body: &str) -> String {
    let reply: Value = serde_json::from_str(body).unwrap_or_default();
    reply["error"]["code"].as_str().or_else(|| reply["tag"].as_str()).unwrap_or_default().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "BSA-0123456789-wxyz";

    fn with_brave() -> WebSearchSetup {
        WebSearchSetup { engine: Engine::Brave, brave_key: KEY.into(), exa_key: String::new() }
    }

    #[test]
    fn each_engine_is_asked_the_way_its_documentation_says() {
        let req = SearchRequest::new(" rust & wasm ").limit(5);
        assert_eq!(Engine::DuckDuckGo.request(&req).unwrap(), None);

        let brave = Engine::Brave.request(&req).unwrap().unwrap();
        assert!(brave.url.starts_with(
            "https://api.search.brave.com/res/v1/web/search?q=rust%20%26%20wasm&count=5&"
        ));
        assert_eq!((brave.key_header, brave.body), ("X-Subscription-Token", None));

        let exa = Engine::Exa.request(&req).unwrap().unwrap();
        let body: Value = serde_json::from_str(&exa.body.unwrap()).unwrap();
        assert_eq!(exa.url, "https://api.exa.ai/search");
        assert_eq!(exa.key_header, "x-api-key");
        assert_eq!((&body["query"], &body["numResults"]), (&json!("rust & wasm"), &json!(5)));
        assert_eq!(body["contents"]["highlights"]["maxCharacters"], json!(SNIPPET_CHARS));
    }

    #[test]
    fn a_search_never_asks_for_more_than_an_engine_gives_or_gives_away() {
        let many = SearchRequest::new("rust").limit(50);
        assert!(Engine::Brave.request(&many).unwrap().unwrap().url.contains("&count=20&"));
        let exa = Engine::Exa.request(&many).unwrap().unwrap().body.unwrap();
        assert!(exa.contains("\"numResults\":10"), "past ten, each result costs more: {exa}");

        // A question somebody dictated at length still finds something.
        let long = SearchRequest::new("word ".repeat(200));
        let url = Engine::Brave.request(&long).unwrap().unwrap().url;
        assert_eq!(url.matches("word").count(), BRAVE_MAX_WORDS);
        let unbroken = SearchRequest::new("\u{e9}".repeat(2000));
        let url = Engine::Brave.request(&unbroken).unwrap().unwrap().url;
        assert_eq!(url.matches("%C3%A9").count(), BRAVE_MAX_CHARS);

        for engine in Engine::ALL {
            assert!(engine.request(&SearchRequest::new("  ")).is_err(), "{engine:?}");
        }
    }

    #[test]
    fn braves_answer_is_read_as_plain_words() {
        let hits = Engine::Brave
            .parse(
                r#"{"type":"search","web":{"type":"search","results":[
                    {"title":"Dune &amp; its sequels","url":"https://example.org/dune",
                     "description":"A <strong>desert</strong> planet &#x27;Arrakis&#x27;","age":"2 days ago"},
                    {"title":"No address at all"},
                    {"title":"Not a page","url":"javascript:alert(1)"},
                    {"title":"","url":"https://example.org/untitled","description":null}]}}"#,
            )
            .unwrap();
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].title, "Dune & its sequels");
        assert_eq!(hits[0].summary, "A desert planet 'Arrakis'");
        assert_eq!(hits[0].source, "web", "so that picking it reads the page");
        assert_eq!(hits[1].title, "https://example.org/untitled");

        // What it sends when it found nothing: no `web` at all.
        assert!(Engine::Brave.parse(r#"{"type":"search","query":{}}"#).unwrap().is_empty());
        assert!(Engine::Brave.parse("<html>").is_err());
    }

    #[test]
    fn exas_answer_is_read_with_what_it_quoted() {
        let hits = Engine::Exa
            .parse(
                r#"{"requestId":"r","results":[
                    {"title":"Dune","url":"https://example.org/dune","author":null,
                     "highlights":["A desert\nplanet.","  ","The spice, if 1 < 2."]},
                    {"title":null,"url":"https://example.org/bare"}]}"#,
            )
            .unwrap();
        assert_eq!(hits[0].summary, "A desert planet. \u{2026} The spice, if 1 < 2.");
        assert_eq!(
            (hits[1].title.as_str(), hits[1].summary.as_str()),
            ("https://example.org/bare", "")
        );
        assert!(Engine::Exa.parse(r#"{"results":[]}"#).unwrap().is_empty());
        assert!(Engine::Exa.parse(r#"{"error":"no","tag":"INVALID"}"#).is_err());
    }

    #[test]
    fn a_long_quotation_is_cut() {
        let words = "spice ".repeat(400);
        let hits = Engine::Exa
            .parse(&json!({ "results": [{ "title": "t", "url": "https://a.example", "highlights": [words] }] }).to_string())
            .unwrap();
        assert!(hits[0].summary.chars().count() <= SNIPPET_CHARS + 1, "{}", hits[0].summary);
    }

    #[test]
    fn a_refusal_says_what_to_do_and_repeats_nothing() {
        let brave = |status, code: &str| {
            Engine::Brave.refusal(
                status,
                &json!({ "error": { "code": code, "detail": KEY, "status": status } }).to_string(),
            )
        };
        let exa = |status, tag: &str| {
            Engine::Exa.refusal(status, &json!({ "error": KEY, "tag": tag }).to_string())
        };
        for said in
            [brave(422, "SUBSCRIPTION_TOKEN_INVALID"), exa(401, "INVALID_API_KEY"), brave(401, "")]
        {
            assert!(said.contains("refused the key") && said.contains("Settings"), "{said}");
            assert!(!said.contains(KEY), "{said}");
        }
        for said in [
            brave(402, "CREDIT_EXHAUSTED"),
            brave(429, "QUOTA_LIMITED"),
            exa(402, "NO_MORE_CREDITS"),
        ] {
            assert!(said.contains("no searches left"), "{said}");
        }
        assert!(brave(429, "RATE_LIMITED").contains("slow down"));
        assert!(brave(404, "SUBSCRIPTION_NOT_FOUND").contains("no plan"));
        assert!(Engine::Exa.refusal(503, "upstream").contains("trouble"));
        assert!(Engine::Brave.refusal(422, "VALIDATION").contains("422"));
        // Somebody on the way, saying nothing about the key.
        let blocked = Engine::Brave.refusal(403, "<html>Blocked by your network</html>");
        assert!(blocked.contains("403") && !blocked.contains("key"), "{blocked}");
    }

    #[test]
    fn a_key_is_never_printed_or_shown() {
        let setup = with_brave();
        assert!(!format!("{setup:?}").contains("0123"), "{setup:?}");
        let info = setup.info();
        assert_eq!((info.brave_key_set, info.brave_key_hint.as_str()), (true, "wxyz"));
        assert_eq!((info.exa_key_set, info.exa_key_hint.as_str()), (false, ""));
        assert_eq!(hint("short"), "", "four of five characters is most of it");
    }

    #[test]
    fn what_a_change_leaves_out_stays() {
        let change =
            WebSearchChange { exa_key: Some(" exa-key-9876 ".into()), ..Default::default() };
        let both = with_brave().changed(&change).unwrap();
        assert_eq!((both.engine, both.brave_key.as_str()), (Engine::Brave, KEY));
        assert_eq!(both.key(Engine::Exa), Some("exa-key-9876"), "trimmed");
        assert_eq!(both.key(Engine::DuckDuckGo), None);

        let change = WebSearchChange { engine: Some(Engine::Exa), ..Default::default() };
        assert_eq!(both.changed(&change).unwrap().engine, Engine::Exa);
        // ...and a key and the choice of it can arrive together.
        let change = WebSearchChange {
            engine: Some(Engine::Exa),
            exa_key: Some("exa-key-9876".into()),
            ..Default::default()
        };
        assert_eq!(WebSearchSetup::default().changed(&change).unwrap().engine, Engine::Exa);
    }

    #[test]
    fn an_engine_without_its_key_is_never_in_use() {
        let change = WebSearchChange { engine: Some(Engine::Exa), ..Default::default() };
        let e = with_brave().changed(&change).unwrap_err();
        assert!(e.to_string().contains("Exa needs a key"), "{e}");

        // Taking out the key in use goes back to the one that wants none.
        let forget = WebSearchChange { brave_key: Some(String::new()), ..Default::default() };
        assert_eq!(with_brave().changed(&forget).unwrap(), WebSearchSetup::default());
    }

    #[test]
    fn what_cannot_go_in_a_header_is_not_a_key() {
        for key in
            ["two words".to_string(), "line\nbreak".into(), "caf\u{e9}".into(), "k".repeat(201)]
        {
            let change = WebSearchChange { brave_key: Some(key.clone()), ..Default::default() };
            assert!(WebSearchSetup::default().changed(&change).is_err(), "{key:?}");
        }
    }

    #[test]
    fn the_sealed_shape_is_the_one_that_was_written() {
        let sealed = serde_json::to_string(&with_brave()).unwrap();
        assert_eq!(sealed, format!(r#"{{"engine":"brave","braveKey":"{KEY}","exaKey":""}}"#));
        assert_eq!(serde_json::to_string(&Engine::DuckDuckGo).unwrap(), "\"duckduckgo\"");
        assert_eq!(
            serde_json::from_str::<WebSearchSetup>("{}").unwrap(),
            WebSearchSetup::default()
        );
        // An engine from a newer build costs the choice and not the keys.
        let newer = sealed.replace("brave\"", "another\"");
        let read = serde_json::from_str::<WebSearchSetup>(&newer).unwrap();
        assert_eq!((read.engine, read.key(Engine::Brave)), (Engine::DuckDuckGo, Some(KEY)));
    }
}
