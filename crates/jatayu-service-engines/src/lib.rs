//! How the command surface talks to a model.
//!
//! What belongs here: the connection a vault's model settings become, the
//! prompt-cache marks and usage metering on it, what a provider's refusal
//! means in words for a person, the one-shot ask that answers in a fixed
//! shape, the streamed answer, and the pictures that go back to a model
//! beside a tool's result; and the providers' decision models, recognisers,
//! voices and picture models, which are asked over the network as the chat
//! models are (those that run on a computer are `jatayu-models`'). Each
//! depends on `jatayu-core` and `jatayu-service-base` and on nothing above.
//!
//! What must never be here: `Service`, a command, the vault's records being
//! read or written, or anything about one domain (mail, news, meetings, the
//! assistant). A caller reads its settings, asks here, and keeps the answer.
//!
//! `jatayu-service` re-exports all of it under the paths it had there
//! (`jatayu_service::llm`, `jatayu_service::quick`), so nothing outside
//! names this crate. Its name starts with `jatayu_service` so that the app's
//! log filter, which matches targets by prefix, still keeps its warnings.

use jatayu_service_base::{error, http};

pub mod decision;
pub mod images;
pub mod llm;
pub mod quick;
pub mod sights;
pub mod speech;
pub mod textstream;
