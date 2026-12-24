//! The harness for the assistant's end-to-end tests: the vault's own, taken in
//! from `jatayu-vault/tests/support`, and what runs a tool call against it the
//! way a model actually would.
//!
//! These tests exist to catch "the assistant marked the wrong task done" one
//! layer up from the offline unit tests in `jatayu_assistant::tools`: a real
//! vault, a real SQLite file, a real cipher, and `tools::dispatch` itself,
//! rather than a fake standing in for any of them.

#![allow(dead_code, unused_imports)]

#[path = "../../../jatayu-vault/tests/support/mod.rs"]
mod vault_support;
pub use vault_support::*;

use jatayu_assistant::tools::{self, ToolContext};
use jatayu_core::Vault;

/// The day every tool-catalogue test in this directory pretends it is.
pub const TODAY: jiff::civil::Date = jiff::civil::Date::constant(2026, 9, 8);

pub fn ctx(vault: &Vault) -> ToolContext<'_> {
    ToolContext {
        vault,
        today: TODAY,
        tz: "UTC",
        conversation: None,
        unattended: false,
        follow_up: false,
        caller: None,
        withheld: &[],
        mail_search: None,
        documents: None,
        assistant_provider: None,
        mail_rate_limit: None,
        after_mail_write: None,
        mail_sorting: None,
        mail_screener: None,
        invite_responder: None,
        calendar_writer: None,
        drafting: None,
    }
}

/// As [`ctx`], but with dreaming's own leash on: every `Write` or
/// `Destructive` tool call `dispatch`s into a [`tools::Drafting`] proposal
/// instead of saving. What `crates/jatayu-assistant/tests/drafting.rs` runs
/// the catalogue through.
pub fn ctx_drafting(vault: &Vault, drafting: tools::Drafting) -> ToolContext<'_> {
    ToolContext { drafting: Some(drafting), ..ctx(vault) }
}

pub fn call(vault: &Vault, tool: &str, args: serde_json::Value) -> serde_json::Value {
    tools::dispatch(&ctx(vault), tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"))
}

pub fn call_err(vault: &Vault, tool: &str, args: serde_json::Value) -> String {
    tools::dispatch(&ctx(vault), tool, &args)
        .map(|v| panic!("{tool} unexpectedly succeeded: {v}"))
        .unwrap_err()
        .to_string()
}
