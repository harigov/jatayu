//! One place that turns a vault's stored connection into a client rig can
//! drive.
//!
//! `jatayu_service::agent` and [`crate::quick`] each open a connection to the model
//! a person configured, and until this existed each did it by hand: both
//! called `openai::CompletionsClient::builder()` directly without ever
//! reading [`Provider`], both wrote out the same `if let` dance to apply a
//! model's temperature and token ceiling, and both wrote out the same
//! empty-bearer trick for a local endpoint that needs no credential. Naming
//! the two steps here is what makes the day a second [`Provider`] arrives a
//! matter of one arm in [`client`], rather than two builders in two files
//! that have to be found and changed together.
//!
//! Beside this file: `marks` (the client every chat request leaves through),
//! `dialect` (what one address wants written into it), `pool` (the HTTP
//! clients they share), `meter` (what a request cost)
//! and `errors` (a refusal in words for a person).

pub use crate::http::OPENROUTER_OUT_OF_CREDIT;
use jatayu_core::llm::{LLMModelConfig, LLMProviderConfig, ModelAccess, Provider, ReasoningEffort};
use rig_agent::AgentBuilder;
use rig_agent::core::providers::openai;

mod dialect;
mod errors;
mod marks;
mod meter;
mod pool;

pub use dialect::mark_cache_breakpoints;
pub use errors::{friendly, friendly_for, refused_effort, refused_pictures, refuses_effort};
pub use marks::CacheMarks;

/// The connection every model request in this crate goes out on.
pub type Client = openai::CompletionsClient<CacheMarks>;

/// Open a connection for `conn`, authenticated with `key` if the provider
/// wants one.
///
/// Returns the builder's own error as text rather than a [`CommandError`],
/// because the two callers give a person two different sentences about the
/// same failure -- "could not start the assistant" against "could not reach
/// the model" -- and which one is right is a fact about the caller, not
/// about the connection.
///
/// [`CommandError`]: crate::error::CommandError
pub fn client(conn: &LLMProviderConfig, key: Option<String>) -> Result<Client, String> {
    open(conn, key, CacheMarks::unmarked(conn.endpoint()))
}

/// Open a connection for a conversation with `access`'s model -- the
/// assistant's turns, a routine's, a research job's -- whose requests repeat
/// one another from the start, and so are worth marking for a provider that
/// caches only what it is told to. See [`CacheMarks`].
///
/// Not for a one-shot request, which is never repeated: a mark on it buys a
/// cache write at a premium that nothing ever reads.
pub fn conversation_client(access: &ModelAccess) -> Result<Client, String> {
    let conn = &access.config.connection;
    let marks = CacheMarks::for_conversation(conn.endpoint(), &access.config.model.model)
        .metered(access.meter.clone());
    open(conn, access.key.clone(), marks)
}

fn open(
    conn: &LLMProviderConfig,
    key: Option<String>,
    marks: CacheMarks,
) -> Result<Client, String> {
    // On a server holding several people, the check every other model request
    // makes: an address on the server's own network is refused unless the
    // administrator lists it. One written as a number never reaches the
    // resolver that would otherwise keep it out.
    crate::http::model_client(conn.endpoint()).map_err(|e| e.message)?;
    match conn.provider {
        // Chat Completions, not the Responses API. Rig's default OpenAI
        // client speaks the newer Responses API, but the whole point of the
        // base-URL override below is that Ollama, LM Studio, vLLM and
        // OpenRouter can be pointed at -- and what they all implement is
        // `/chat/completions`. Choosing the Responses API here would make the
        // setting that exists for local models work everywhere except local
        // models.
        Provider::OpenAi => openai::CompletionsClient::builder()
            .http_client(marks)
            .base_url(conn.endpoint())
            // A local model needs no credential and is usually configured
            // without one, and the endpoint ignores whatever is sent -- so a
            // keyless configuration sends an empty bearer rather than
            // omitting the step, which would leave the builder's auth type
            // unresolved. See `Provider::needs_key` for when a key is
            // insisted on at all.
            .api_key::<rig_agent::core::client::BearerAuth>(key.unwrap_or_default())
            .build()
            .map_err(|e| e.to_string()),
    }
}

/// Open a connection to the model the vault handed out -- what every caller
/// holding a [`ModelAccess`] wants, which is all of them.
///
/// The access's meter, when the server's shared models are what it hands
/// out, rides on the connection, so that every request counts against the
/// person it was made for. See [`CacheMarks`].
pub fn client_for(access: &ModelAccess) -> Result<Client, String> {
    let conn = &access.config.connection;
    let marks = CacheMarks::unmarked(conn.endpoint()).metered(access.meter.clone());
    open(conn, access.key.clone(), marks)
}

/// Apply a model's temperature, token ceiling and reasoning effort to a
/// builder.
///
/// Generic over rig's tool-registration typestate so this can run whichever
/// side of tool registration a caller is on; every caller today runs it
/// before, which is why the builder's typestate note travels with them
/// rather than with this. `None` on any field leaves the provider's own
/// default alone rather than forcing one.
///
/// Every request to a model goes through here -- the assistant's turns, a
/// research job's, the quick asks and the mail features through
/// [`crate::quick::run_prompt`], a meeting's summary -- so this is the one
/// place a tier's settings reach the wire.
pub fn configure<T>(mut builder: AgentBuilder<T>, model: &LLMModelConfig) -> AgentBuilder<T> {
    // A model told to reason is not also sent a temperature. OpenAI's
    // reasoning models take one only at effort `none` and refuse the request
    // otherwise -- and the Small model's temperature of nought is a default
    // the models pane does not show, so somebody who picked Low there would
    // have no way to find what broke. A model that reasons picks its own
    // sampling anyway.
    let reasons = model.reasoning_effort.is_some_and(|e| e != ReasoningEffort::None);
    if let Some(temperature) = model.temperature
        && !reasons
    {
        builder = builder.temperature(temperature);
    }
    if let Some(max_tokens) = model.max_tokens {
        builder = builder.max_tokens(u64::from(max_tokens));
    }
    // Rig has no field of its own for this on chat completions, so it rides
    // in the additional parameters, which are flattened into the request
    // body. Nothing else here sets them; a second `additional_params` call
    // would replace this one rather than merge with it.
    if let Some(effort) = model.reasoning_effort {
        builder = builder.additional_params(serde_json::json!({ "reasoning_effort": effort }));
    }
    builder
}
