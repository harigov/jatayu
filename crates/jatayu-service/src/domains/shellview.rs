//! `badge_count` and `tray_summary`: the desktop's badge and tray lines,
//! asked wherever the vault is. See [`crate::shellview`].
//!
//! Scoped `All`, as `glance` is: the badge adds up tasks, mail and the
//! assistant's unseen work, and the tray names a routine and a meeting, so a
//! client granted only one of those would learn the others through it.

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::Service;
use crate::shellview::{BadgeSources, TraySummary};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeArgs {
    #[serde(default)]
    pub sources: BadgeSources,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayArgs {
    /// Whether to work out the current or next meeting too.
    #[serde(default)]
    pub meeting: bool,
}

async fn badge_count(svc: Arc<Service>, _ctx: Ctx, args: BadgeArgs) -> CommandResult<u64> {
    // Reads the vault's own tables and, for mail, an index: off the async
    // threads, as every other read is.
    crate::service::blocking(move || Ok(svc.badge_count(args.sources))).await
}

async fn tray_summary(svc: Arc<Service>, _ctx: Ctx, args: TrayArgs) -> CommandResult<TraySummary> {
    crate::service::blocking(move || Ok(svc.tray_summary(args.meeting))).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "badge_count", scope: All, effect: Read,
        // The shell's own once-a-minute read for the app icon's count. On main it
        // read the vault directly and never reached here; now it comes through the
        // session so a vault on another computer answers it too, and must not count
        // as somebody at the desk.
        idle: true,
        args: BadgeArgs, returns: "number",
        signature: &[("sources", "BadgeSources", false)],
        run: badge_count,
    },
    command! {
        name: "tray_summary", scope: All, effect: Read,
        // The shell's own once-a-minute read for the tray's lines, idle for
        // `badge_count`'s reason.
        idle: true,
        args: TrayArgs, returns: "TraySummary",
        signature: &[("meeting", "boolean", false)],
        run: tray_summary,
    },
];
