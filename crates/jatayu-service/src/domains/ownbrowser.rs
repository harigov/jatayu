//! The two things the browser extension says to have a page read in the
//! person's own browser: "is there a page to read?", and what it read. Called
//! through the loopback listener or a sharing server
//! (`jatayu_server::extension`), under [`Scope::Ask`](crate::ctx::Scope::Ask).
//!
//! What is behind them is [`crate::browser::own`]. A page is handed only to a
//! browser that asks, and taken back only from the one it was handed to.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::browser::own::{self, Read, Wanted};
use crate::command;
use crate::ctx::Ctx;
use crate::domains::Nothing;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::Service;

/// How long a browser that asks is kept waiting for a page before it is told
/// there is none. Under the half minute after which Chrome puts an extension
/// that is doing nothing to sleep, so that asking again keeps it awake.
const HOLD: Duration = Duration::from_secs(20);

/// What `answer_page` takes: the page, or why there is none.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerPage {
    /// The id the page was asked for under.
    pub id: String,
    pub ok: bool,
    /// With `ok`.
    #[serde(default)]
    pub page: Option<Read>,
    /// Without it.
    #[serde(default)]
    pub error: String,
}

/// The next page for the caller's browser to read, waiting a while for one.
/// `null` when there was none.
async fn wanted_page(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<Option<Wanted>> {
    // A locked vault has no turns, and says so rather than keep a browser
    // waiting on it.
    svc.require_unlocked()?;
    Ok(svc.state.own_browser.next(&ctx.caller, HOLD).await)
}

/// What the caller's browser made of a page it was asked to read. `false`
/// when nobody is waiting for it any more.
async fn answer_page(svc: Arc<Service>, ctx: Ctx, args: AnswerPage) -> CommandResult<bool> {
    let answer = match (args.ok, args.page) {
        (true, Some(page)) => Ok(page),
        (true, None) => {
            return Err(CommandError::new(codes::INVALID, "an answer that is ok needs a page"));
        }
        (false, _) => Err(own::error_of(&args.error)),
    };
    Ok(svc.state.own_browser.answer(&ctx.caller, &args.id, answer))
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "wanted_page", scope: Ask, effect: Read,
        // Asked over and over for as long as the browser is open. Nobody is at
        // the vault for it.
        idle: true,
        args: Nothing, returns: "WantedPage | null", signature: &[],
        run: wanted_page,
    },
    command! {
        name: "answer_page", scope: Ask, effect: Read,
        // The browser's answer to a turn that is running, which changes no
        // record.
        idle: true,
        args: AnswerPage, returns: "boolean",
        signature: &[
            ("id", "string", true),
            ("ok", "boolean", true),
            ("page", "OwnBrowserPage | null", false),
            ("error", "string", false),
        ],
        run: answer_page,
    },
];
