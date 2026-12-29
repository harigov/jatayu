//! OpenRouter in one tap: sign in, and every empty model card is filled.
//!
//! One OpenRouter account serves every model, and Jatayu only ever sends it
//! requests that ask for providers that keep nothing of them -- see
//! [`jatayu_core::llm::openrouter`] for the rule and for what each card is
//! filled with. The page asks the shell for a loopback catcher, opens the
//! address [`openrouter_connect_begin`] makes, and hands what comes back to
//! [`openrouter_connect_finish`], which turns the code into a key, stores it
//! where any key for that endpoint is stored (see
//! [`Vault::set_model_key`](jatayu_core::Vault::set_model_key)) and fills the
//! cards that were empty. [`openrouter_use_everywhere`] is the same for every
//! card, and [`openrouter_account`] says what is left to spend.
//!
//! OpenRouter's bot check can refuse the sign-in sheet a phone app opens, so
//! a sign-in may also be begun with no callback: the person opens the address
//! in their own browser, OpenRouter shows them a code, and they paste it.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jatayu_core::activity::SecurityEvent;
use jatayu_core::imagegen::{ImageConfig, ImageGeneratorConfig};
use jatayu_core::llm::openrouter::{self, BASE, Tier};
use jatayu_core::llm::{
    LLMConfig, LLMModelConfig, LLMProviderConfig, ModelSettings, ModelSlot, Provider,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Kind, Op};
use crate::http;
use crate::modellist::{self, ModelKind};
use crate::service::{Service, blocking};

/// How long a sign-in may take between the page asking for the address and
/// bringing the code back. Somebody may have to log in to OpenRouter first.
const SIGN_IN_LIFETIME: Duration = Duration::from_secs(15 * 60);

/// What an answer from OpenRouter may weigh: a key and a few numbers.
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// The sentence for a sign-in nobody is waiting on.
const SIGN_IN_ENDED: &str = "That sign-in has ended; start again.";

/// The sentence for a pasted code OpenRouter would not take. A code works
/// once and for ten minutes, so the way on is always another one.
const PASTED_CODE_REFUSED: &str = "OpenRouter didn’t accept that code. Get a new one with Sign \
                                   in with your own browser and paste it within 10 minutes.";

const NOT_CONNECTED: &str = "OpenRouter isn’t connected.";

/// A sign-in that has been started and not yet finished: the secret half of
/// the proof, which never leaves this computer until the code is exchanged.
struct Pending {
    verifier: String,
    made: Instant,
    /// Begun with no callback, so the code is typed in by hand: it may be
    /// mistyped, and the sign-in is then kept for another try.
    pasted: bool,
}

/// The sign-ins in progress, by their `state`.
///
/// Kept in memory only: a sign-in that outlives the app is one to start
/// again, and the verifier is not something to write down. The state is 32
/// random bytes, so one person's call cannot finish another's sign-in even
/// on a server holding several vaults.
static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 32 random bytes, as base64url without padding: what a `state` and a
/// PKCE verifier are.
fn random_token() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes[..]);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The PKCE challenge for `verifier`: its SHA-256, as base64url.
fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The address OpenRouter asks for a key at.
///
/// `callback` is the shell's loopback catcher. OpenRouter wants the host
/// written `localhost`, and does not hand back a `state` of its own, so the
/// state is put in the callback itself: the redirect then carries it, and
/// the catcher, which demands one, finds it. It is also on the address, which
/// is where the catcher reads what it expects. With no `callback`, OpenRouter
/// shows a one-time code to copy instead of sending the browser anywhere.
fn authorisation_url(
    callback: Option<&str>,
    state: &str,
    challenge: &str,
) -> CommandResult<String> {
    let bad = || {
        CommandError::new(
            codes::INVALID,
            "OpenRouter can only send you back to this computer: the address to return to \
             must be a loopback address.",
        )
    };
    let mut url = reqwest::Url::parse("https://openrouter.ai/auth").map_err(|_| bad())?;
    if let Some(callback) = callback {
        let mut back = reqwest::Url::parse(callback.trim()).map_err(|_| bad())?;
        if back.scheme() != "http" || !jatayu_core::llm::is_loopback(back.as_str()) {
            return Err(bad());
        }
        back.set_host(Some("localhost")).map_err(|_| bad())?;
        back.query_pairs_mut().append_pair("state", state);
        url.query_pairs_mut().append_pair("callback_url", back.as_str());
    }
    url.query_pairs_mut()
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("key_label", "Jatayu");
    Ok(url.into())
}

/// The code in what somebody pasted. They may copy the whole address their
/// browser is on, or the code with the spaces around it.
fn pasted_code(text: &str) -> String {
    let text = text.trim();
    let query = text.split_once('?').map_or(text, |(_, query)| query);
    let query = query.split('#').next().unwrap_or(query);
    reqwest::Url::parse(&format!("http://pasted.invalid/?{query}"))
        .ok()
        .and_then(|url| url.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned()))
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| text.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectBegin {
    /// The shell's loopback catcher, `http://127.0.0.1:<port>/callback`.
    /// Left out when the person will paste the code OpenRouter shows them.
    #[serde(default)]
    pub callback: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterBegun {
    /// Where to send the person to sign in.
    pub url: String,
    /// What the catcher must see come back with the code.
    pub state: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectFinish {
    pub state: String,
    pub code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterConnected {
    /// The cards that were filled: `large`, `medium`, `small` and
    /// `pictures`.
    pub filled: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterAccount {
    /// What the key is called at OpenRouter: Jatayu's own is "Jatayu".
    pub label: Option<String>,
    /// The key's spending limit, when it has one.
    pub limit: Option<f64>,
    pub limit_remaining: Option<f64>,
    /// What the key has spent.
    pub usage: f64,
    pub is_free_tier: bool,
    /// The account's credit bought, and spent. Left out when the key may
    /// not read them.
    pub total_credits: Option<f64>,
    pub total_usage: Option<f64>,
}

async fn openrouter_connect_begin(
    _svc: Arc<Service>,
    _ctx: Ctx,
    args: ConnectBegin,
) -> CommandResult<OpenRouterBegun> {
    let state = random_token();
    let verifier = random_token();
    let url = authorisation_url(args.callback.as_deref(), &state, &challenge_of(&verifier))?;
    let pasted = args.callback.is_none();
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    pending.retain(|_, p| p.made.elapsed() < SIGN_IN_LIFETIME);
    pending.insert(state.clone(), Pending { verifier, made: Instant::now(), pasted });
    Ok(OpenRouterBegun { url, state })
}

/// What OpenRouter said to a request, with the statuses every call here reads
/// the same way. The body is read with a cap, and never echoed.
async fn answer(request: reqwest::RequestBuilder, refused: CommandError) -> CommandResult<Value> {
    let response = request
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|e| http::transport_to("openrouter.ai", &e))?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            400 | 401 | 403 | 404 | 422 => refused,
            402 => CommandError::new(codes::FORBIDDEN, crate::llm::OPENROUTER_OUT_OF_CREDIT),
            _ => http::status_error("openrouter.ai", status, "OpenRouter"),
        });
    }
    let bytes = http::read_capped(response, MAX_RESPONSE_BYTES, || {
        "openrouter.ai sent back more than this app will read".into()
    })
    .await?;
    serde_json::from_slice(&bytes).map_err(|_| {
        CommandError::new(codes::UNREADABLE, "openrouter.ai sent back an answer that is not JSON")
    })
}

/// Turn the code the catcher brought into a key.
async fn exchange(code: &str, verifier: &str, pasted: bool) -> CommandResult<String> {
    let body = serde_json::json!({
        "code": code,
        "code_verifier": verifier,
        "code_challenge_method": "S256",
    });
    let request = http::client()?.post(format!("{BASE}/auth/keys")).json(&body);
    let refused = CommandError::new(
        codes::INVALID,
        if pasted {
            PASTED_CODE_REFUSED
        } else {
            "OpenRouter did not accept that sign-in; start again."
        },
    );
    let reply = answer(request, refused).await?;
    reply
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .ok_or_else(|| CommandError::new(codes::UNREADABLE, "OpenRouter did not send back a key"))
}

/// The models OpenRouter offers for chat and for pictures, read with `key`:
/// the zero-retention lists, without `:free` and `:batch` -- see
/// [`modellist::list_models`].
struct Offered {
    chat: Vec<String>,
    pictures: Vec<String>,
}

impl Offered {
    async fn read(svc: &Service, key: &str) -> CommandResult<Self> {
        fn ids(list: Vec<modellist::ModelChoice>) -> Vec<String> {
            list.into_iter().map(|m| m.id).collect()
        }
        let chat =
            modellist::list_models(svc, ModelKind::Chat, BASE, Some(key.to_string())).await?;
        // A list of pictures that cannot be read is no reason to refuse the
        // rest: the picture card stays empty, and can be filled by hand.
        let pictures = modellist::list_models(svc, ModelKind::Image, BASE, Some(key.to_string()))
            .await
            .unwrap_or_default();
        Ok(Self { chat: ids(chat), pictures: ids(pictures) })
    }

    fn pick(&self, tier: Tier) -> Option<String> {
        let list = if tier == Tier::Pictures { &self.pictures } else { &self.chat };
        let available: Vec<&str> = list.iter().map(String::as_str).collect();
        openrouter::pick(tier, &available).map(str::to_string)
    }
}

/// The connection a card at OpenRouter has.
fn at_openrouter() -> LLMProviderConfig {
    LLMProviderConfig { provider: Provider::OpenAi, base_url: Some(BASE.to_string()) }
}

/// Point `tier`'s card at OpenRouter's `model`, leaving everything else the
/// card says (its effort, its reply limit) to the card's own starting point.
fn set_tier(settings: &mut ModelSettings, tier: Tier, model: String) {
    let card = |base: LLMModelConfig| LLMConfig {
        connection: at_openrouter(),
        model: LLMModelConfig { model: model.clone(), ..base },
    };
    match tier {
        Tier::Large => settings.large = Some(card(LLMModelConfig::large())),
        Tier::Medium => settings.medium = card(LLMModelConfig::assistant()),
        Tier::Small => settings.small = Some(card(LLMModelConfig::quick())),
        Tier::Pictures => {
            settings.image = Some(ImageConfig::new(ImageGeneratorConfig::Compatible {
                base_url: BASE.to_string(),
                model,
            }));
        }
    }
}

/// Whether `tier` has not been chosen: what a connection fills.
fn is_empty(settings: &ModelSettings, tier: Tier) -> bool {
    match tier {
        Tier::Large => settings.large_unset(),
        Tier::Medium => settings.medium_unset(),
        Tier::Small => settings.small_unset(),
        Tier::Pictures => settings.image_unset(),
    }
}

/// A card that points at OpenRouter, to file its key under. Keys are filed
/// by the address written on the card, so one at exactly [`BASE`] -- the
/// address a connection fills cards with and the key is read back from -- is
/// taken before one at another of OpenRouter's (a regional host, say).
fn card_at_openrouter(settings: &ModelSettings) -> Option<ModelSlot> {
    const SLOTS: [ModelSlot; 8] = [
        ModelSlot::Large,
        ModelSlot::Medium,
        ModelSlot::Small,
        ModelSlot::VoiceMode,
        ModelSlot::Image,
        ModelSlot::Decision,
        ModelSlot::Speech,
        ModelSlot::Voice,
    ];
    let at = |wanted: &dyn Fn(&str) -> bool| {
        SLOTS.into_iter().find(|slot| settings.endpoint_of(*slot).is_some_and(wanted))
    };
    at(&|e| e.trim_end_matches('/') == BASE).or_else(|| at(&openrouter::is_openrouter))
}

/// Fill cards from `offered`: the empty ones, or all of them when `all`.
/// Answers the tiers that were set. A tier none of whose presets is on the
/// list is left as it was.
fn fill(settings: &mut ModelSettings, offered: &Offered, all: bool) -> Vec<Tier> {
    let mut filled = Vec::new();
    for tier in Tier::ALL {
        if !all && !is_empty(settings, tier) {
            continue;
        }
        if let Some(model) = offered.pick(tier) {
            set_tier(settings, tier, model);
            filled.push(tier);
        }
    }
    filled
}

/// What connecting fills: the empty cards. Connecting again replaces the key
/// and leaves chosen models alone, so with nothing to fill the settings stay
/// as they were and the key goes where a card already points. With every
/// card chosen and none at OpenRouter, the key would have nowhere to be kept
/// and the sign-in, spent by then, would be lost: Large moves, since
/// connecting was asked for, and the answer says so -- to Large's preset, or
/// failing that the first of the other tiers' presets OpenRouter lists, or
/// failing that the first model it lists at all.
fn fill_on_connect(settings: &mut ModelSettings, offered: &Offered) -> Vec<Tier> {
    let mut filled = fill(settings, offered, false);
    if card_at_openrouter(settings).is_some() {
        return filled;
    }
    let model = [Tier::Large, Tier::Medium, Tier::Small]
        .into_iter()
        .find_map(|tier| offered.pick(tier))
        .or_else(|| offered.chat.iter().find(|id| openrouter::offered(id)).cloned());
    if let Some(model) = model {
        set_tier(settings, Tier::Large, model);
        filled.push(Tier::Large);
    }
    filled
}

/// Save `settings` and tell the interface what moved: the settings, and the
/// accounts whose mail acknowledgement a change of endpoint clears.
async fn save(
    svc: &Service,
    ctx: &Ctx,
    settings: ModelSettings,
    key: Option<String>,
) -> CommandResult<()> {
    let vault = svc.require()?;
    blocking(move || {
        let slot = card_at_openrouter(&settings).ok_or_else(|| {
            CommandError::new(
                codes::INVALID,
                "None of your models is set to OpenRouter, so there is nowhere to keep its \
                 key. Choose OpenRouter for one of them, then connect again.",
            )
        })?;
        vault.save_model_settings(&settings)?;
        if let Some(key) = key {
            vault.set_model_key(slot, &key)?;
        }
        Ok(())
    })
    .await?;
    let touched = crate::touched::current();
    crate::events::emit_touched(
        svc.events().as_ref(),
        ctx.origin(),
        &touched,
        Kind::Account,
        Op::Updated,
    );
    Ok(())
}

fn connected(filled: Vec<Tier>) -> OpenRouterConnected {
    OpenRouterConnected { filled: filled.into_iter().map(|t| t.name().to_string()).collect() }
}

async fn openrouter_connect_finish(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ConnectFinish,
) -> CommandResult<OpenRouterConnected> {
    // Before the sign-in is spent: a refused call leaves it to be tried again.
    ctx.require_owner_for_destination(svc.now())?;
    let found = {
        let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
        pending.retain(|_, p| p.made.elapsed() < SIGN_IN_LIFETIME);
        pending.remove(&args.state)
    };
    let signing_in = found.ok_or_else(|| CommandError::new(codes::INVALID, SIGN_IN_ENDED))?;
    let code = if signing_in.pasted { pasted_code(&args.code) } else { args.code.trim().into() };
    let key = match exchange(&code, &signing_in.verifier, signing_in.pasted).await {
        Ok(key) => key,
        Err(e) => {
            // A pasted code can be mistyped or the network can drop: the
            // person tries again on the same sign-in rather than losing it.
            if signing_in.pasted {
                let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
                pending.insert(args.state, signing_in);
            }
            return Err(e);
        }
    };
    let offered = Offered::read(&svc, &key).await?;

    let vault = svc.require()?;
    let mut settings = blocking(move || Ok(vault.model_settings()?)).await?;
    let filled = fill_on_connect(&mut settings, &offered);
    save(&svc, &ctx, settings, Some(key)).await?;
    crate::activity::note_security(&svc, &ctx, SecurityEvent::AiKeyChanged, "OpenRouter", true);
    crate::security::say_destination_changed(&svc, &ctx);
    Ok(connected(filled))
}

async fn openrouter_use_everywhere(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<OpenRouterConnected> {
    ctx.require_owner_for_destination(svc.now())?;
    let vault = svc.require()?;
    let key = blocking({
        let vault = vault.clone();
        move || Ok(vault.model_key_at(BASE)?)
    })
    .await?
    .ok_or_else(|| {
        CommandError::new(codes::INVALID, format!("{NOT_CONNECTED} Connect it first."))
    })?;
    let offered = Offered::read(&svc, &key).await?;
    let mut settings = blocking(move || Ok(vault.model_settings()?)).await?;
    let filled = fill(&mut settings, &offered, true);
    save(&svc, &ctx, settings, None).await?;
    if !filled.is_empty() {
        crate::activity::note_security(&svc, &ctx, SecurityEvent::AiKeyChanged, "OpenRouter", true);
    }
    crate::security::say_destination_changed(&svc, &ctx);
    Ok(connected(filled))
}

fn number(value: &Value, field: &str) -> Option<f64> {
    value.get(field).and_then(Value::as_f64)
}

/// The account of the key kept here, or of `key`: one somebody just typed,
/// asked about before it takes the place of one that works.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WhoseAccount {
    #[serde(default)]
    key: Option<String>,
}

async fn openrouter_account(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: WhoseAccount,
) -> CommandResult<OpenRouterAccount> {
    let vault = svc.require()?;
    let typed = args.key.map(|key| key.trim().to_string()).filter(|key| !key.is_empty());
    let key = match typed {
        Some(key) => key,
        None => blocking(move || Ok(vault.model_key_at(BASE)?))
            .await?
            .ok_or_else(|| CommandError::new(codes::NOT_FOUND, NOT_CONNECTED))?,
    };
    let client = http::client()?;
    let refused = || {
        CommandError::new(
            codes::FORBIDDEN,
            "OpenRouter refused the key. Connect to OpenRouter again.",
        )
    };
    let key_info = answer(client.get(format!("{BASE}/key")).bearer_auth(&key), refused()).await?;
    let data = key_info.get("data").unwrap_or(&key_info);
    // What the key may read of the account is up to OpenRouter: a key that
    // may not (a 403) simply has no totals to show.
    let credits =
        answer(client.get(format!("{BASE}/credits")).bearer_auth(&key), refused()).await.ok();
    let credits = credits.as_ref().map(|c| c.get("data").unwrap_or(c));
    Ok(OpenRouterAccount {
        label: data.get("label").and_then(Value::as_str).map(str::to_string),
        limit: number(data, "limit"),
        limit_remaining: number(data, "limit_remaining"),
        usage: number(data, "usage").unwrap_or(0.0),
        is_free_tier: data.get("is_free_tier").and_then(Value::as_bool).unwrap_or(false),
        total_credits: credits.and_then(|c| number(c, "total_credits")),
        total_usage: credits.and_then(|c| number(c, "total_usage")),
    })
}

// `Agent`, as the other model commands are, and for the same reason: what
// this does is what `set_model_key` and `save_model_settings` do between
// them, which is as much as a client granted the assistant could already do.
pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "openrouter_connect_begin", scope: Agent, effect: Read,
        args: ConnectBegin, returns: "OpenRouterBegun",
        signature: &[("callback", "string", false)],
        run: openrouter_connect_begin,
    },
    command! {
        name: "openrouter_connect_finish", scope: Agent, effect: Write,
        change: Settings / Updated,
        sensitive: true,
        args: ConnectFinish, returns: "OpenRouterConnected",
        signature: &[("state", "string", true), ("code", "string", true)],
        run: openrouter_connect_finish,
    },
    command! {
        name: "openrouter_use_everywhere", scope: Agent, effect: Write,
        change: Settings / Updated,
        args: Nothing, returns: "OpenRouterConnected", signature: &[],
        run: openrouter_use_everywhere,
    },
    command! {
        name: "openrouter_account", scope: Agent, effect: Read,
        args: WhoseAccount, returns: "OpenRouterAccount",
        signature: &[("key", "string | null", false)],
        run: openrouter_account,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_the_verifier_s_sha256_in_base64url() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn the_address_has_the_state_the_localhost_callback_and_the_challenge() {
        let url = authorisation_url(Some("http://127.0.0.1:4821/callback"), "st", "ch").unwrap();
        let url = reqwest::Url::parse(&url).unwrap();
        assert_eq!(url.host_str(), Some("openrouter.ai"));
        assert_eq!(url.path(), "/auth");
        let pairs: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs["callback_url"], "http://localhost:4821/callback?state=st");
        assert_eq!(pairs["code_challenge"], "ch");
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert_eq!(pairs["state"], "st");
        assert_eq!(pairs["key_label"], "Jatayu");
    }

    #[test]
    fn only_a_callback_on_this_computer_is_taken() {
        for callback in ["https://evil.example/callback", "http://evil.example/cb", "nonsense", ""]
        {
            assert!(authorisation_url(Some(callback), "s", "c").is_err(), "{callback}");
        }
    }

    #[test]
    fn with_no_callback_the_address_asks_for_a_code_to_copy() {
        let url = authorisation_url(None, "st", "ch").unwrap();
        let url = reqwest::Url::parse(&url).unwrap();
        let pairs: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert!(!pairs.contains_key("callback_url"));
        assert_eq!(pairs["code_challenge"], "ch");
        assert_eq!(pairs["code_challenge_method"], "S256");
    }

    #[test]
    fn a_pasted_code_is_trimmed_and_read_out_of_an_address() {
        for (pasted, code) in [
            ("  abc123 \n", "abc123"),
            ("https://openrouter.ai/auth?code=abc123", "abc123"),
            ("http://localhost:1/callback?state=s&code=a%2Fb#top", "a/b"),
            ("code=abc123", "abc123"),
            ("abc=", "abc="),
        ] {
            assert_eq!(pasted_code(pasted), code, "{pasted}");
        }
    }

    #[test]
    fn a_state_and_a_verifier_are_32_random_bytes() {
        let (a, b) = (random_token(), random_token());
        assert_ne!(a, b);
        assert_eq!(URL_SAFE_NO_PAD.decode(&a).unwrap().len(), 32);
    }

    fn listed(chat: &[&str], pictures: &[&str]) -> Offered {
        Offered {
            chat: chat.iter().map(|s| s.to_string()).collect(),
            pictures: pictures.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_connection_fills_the_empty_cards_and_leaves_the_chosen_ones() {
        let offered = listed(
            &[
                "anthropic/claude-opus-5.5",
                "anthropic/claude-sonnet-5.5",
                "anthropic/claude-haiku-5.5",
            ],
            &["google/gemini-nano-banana-3"],
        );
        let mut settings =
            ModelSettings { small: Some(LLMConfig::small()), ..ModelSettings::default() };
        let filled = fill(&mut settings, &offered, false);
        assert_eq!(filled, [Tier::Large, Tier::Medium, Tier::Pictures]);
        assert_eq!(settings.small, Some(LLMConfig::small()), "a chosen card is left");
        assert_eq!(settings.large.as_ref().unwrap().endpoint(), BASE);
        assert_eq!(settings.medium.model.model, "anthropic/claude-sonnet-5.5");
        assert_eq!(settings.image.as_ref().unwrap().endpoint(), Some(BASE));
        assert_eq!(card_at_openrouter(&settings), Some(ModelSlot::Large));
    }

    #[test]
    fn using_it_everywhere_replaces_every_card_it_has_a_model_for() {
        let offered = listed(&["anthropic/claude-opus-5.5", "anthropic/claude-haiku-5.5"], &[]);
        let mut settings =
            ModelSettings { small: Some(LLMConfig::small()), ..ModelSettings::default() };
        let filled = fill(&mut settings, &offered, true);
        assert_eq!(filled, [Tier::Large, Tier::Small]);
        assert_eq!(settings.small.as_ref().unwrap().model.model, "anthropic/claude-haiku-5.5");
        assert_eq!(settings.medium, LLMConfig::medium(), "no preset listed, so untouched");
        assert!(settings.image.is_none());
    }

    #[test]
    fn connecting_with_every_card_chosen_moves_large_so_the_key_has_a_home() {
        let offered = listed(&["anthropic/claude-opus-5.5"], &[]);
        let mut medium = LLMConfig::medium();
        medium.model.model = "somebody-else/medium".into();
        let mut settings = ModelSettings {
            large: Some(LLMConfig::small()),
            medium,
            small: Some(LLMConfig::small()),
            ..ModelSettings::default()
        };
        assert_eq!(fill(&mut settings.clone(), &offered, false), [], "nothing is empty");
        let filled = fill_on_connect(&mut settings, &offered);
        assert_eq!(filled, [Tier::Large]);
        assert_eq!(card_at_openrouter(&settings), Some(ModelSlot::Large));
        assert_eq!(settings.small, Some(LLMConfig::small()), "the others are left");
    }

    #[test]
    fn connecting_with_no_preset_listed_still_gives_the_key_a_card() {
        let offered = listed(&["mistralai/mistral-large", "anthropic/claude-haiku-5.5"], &[]);
        let mut medium = LLMConfig::medium();
        medium.model.model = "somebody-else/medium".into();
        let mut settings = ModelSettings {
            large: Some(LLMConfig::small()),
            medium,
            small: Some(LLMConfig::small()),
            ..ModelSettings::default()
        };
        assert_eq!(fill_on_connect(&mut settings, &offered), [Tier::Large]);
        let large = settings.large.as_ref().unwrap();
        assert_eq!(large.model.model, "anthropic/claude-haiku-5.5", "Small's preset, listed");
        assert_eq!(card_at_openrouter(&settings), Some(ModelSlot::Large));

        let mut settings = ModelSettings { large: Some(LLMConfig::small()), ..settings };
        let offered = listed(&["mistralai/mistral-large"], &[]);
        assert_eq!(fill_on_connect(&mut settings, &offered), [Tier::Large]);
        assert_eq!(settings.large.unwrap().model.model, "mistralai/mistral-large");
    }

    #[test]
    fn the_key_goes_under_a_card_at_openrouter_s_own_address_first() {
        let regional = LLMConfig {
            connection: LLMProviderConfig {
                provider: Provider::OpenAi,
                base_url: Some("https://eu.openrouter.ai/api/v1".into()),
            },
            model: LLMModelConfig::large(),
        };
        let mut settings = ModelSettings { large: Some(regional), ..ModelSettings::default() };
        assert_eq!(card_at_openrouter(&settings), Some(ModelSlot::Large), "any of OpenRouter's");
        set_tier(&mut settings, Tier::Small, "anthropic/claude-haiku-5.5".into());
        assert_eq!(card_at_openrouter(&settings), Some(ModelSlot::Small), "the exact address");
    }

    #[test]
    fn connecting_again_leaves_the_cards_alone() {
        let offered = listed(&["anthropic/claude-opus-5.5"], &[]);
        let mut settings = ModelSettings::default();
        fill(&mut settings, &offered, false);
        let before = settings.clone();
        assert_eq!(fill_on_connect(&mut settings, &offered), []);
        assert_eq!(settings, before);
    }

    #[test]
    fn a_settings_with_nothing_at_openrouter_has_no_card_to_file_a_key_under() {
        assert_eq!(card_at_openrouter(&ModelSettings::default()), None);
    }
}
