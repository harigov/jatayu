//! What happened, for the page that shows it -- `jatayu_core::activity`.
//!
//! Scoped `All`: a row may name mail, money, health or whoever was at which
//! device, whatever it is about. Never announced: it is written beside the
//! things that are, and the page reads again on those.

use std::sync::Arc;

use jatayu_core::activity::{Activity, ActivityPage, ActivityQuery, SecurityEvent};
use jatayu_core::id::ActivityId;
use serde::{Deserialize, Serialize};

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::Service;

#[derive(Deserialize, Default)]
pub struct ListActivity {
    #[serde(default)]
    pub query: ActivityQuery,
}

#[derive(Deserialize)]
pub struct ActivityRef {
    pub id: ActivityId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepActivity {
    /// Days; absent or `null` for good.
    #[serde(default)]
    pub days: Option<u32>,
}

/// How long it is kept, as Settings shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityKept {
    pub days: Option<u32>,
}

async fn list_activity(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ListActivity,
) -> CommandResult<ActivityPage> {
    svc.on_vault_listing(move |v| v.activities(&args.query)).await
}

async fn get_activity(svc: Arc<Service>, _ctx: Ctx, args: ActivityRef) -> CommandResult<Activity> {
    svc.on_vault(move |v| v.activity(args.id)).await
}

async fn activity_kept(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<ActivityKept> {
    svc.on_vault(|v| Ok(ActivityKept { days: v.activity_kept_for()? })).await
}

async fn keep_activity(
    svc: Arc<Service>,
    ctx: Ctx,
    args: KeepActivity,
) -> CommandResult<ActivityKept> {
    let now = svc.now();
    let days = args.days;
    let shorter = svc
        .on_vault(move |v| {
            let before = v.activity_kept_for()?;
            v.keep_activity_for(days, now)?;
            Ok(days.is_some_and(|days| before.is_none_or(|before| days < before)))
        })
        .await?;
    // Only what lets go of something sooner is somebody covering their tracks.
    if let (true, Some(days)) = (shorter, days) {
        let kept = match days {
            365 => "Kept for 1 year".to_string(),
            days => format!("Kept for {days} days"),
        };
        crate::activity::note_security(&svc, &ctx, SecurityEvent::ActivityShortened, &kept, true);
    }
    Ok(ActivityKept { days })
}

async fn clear_activity(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<u64> {
    let on = svc.clone();
    let cleared = svc.on_vault(move |v| crate::activity::clear(&on, v)).await?;
    // After, so that the row saying so is not among what went.
    crate::activity::note_security(&svc, &ctx, SecurityEvent::ActivityCleared, "", true);
    Ok(cleared)
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "list_activity", scope: All, effect: Read,
        // Read again every little while by an open page, as notices are: a page
        // left open must not keep the key in memory.
        idle: true,
        args: ListActivity, returns: "ActivityPage",
        signature: &[("query", "ActivityQuery", false)],
        run: list_activity,
    },
    command! {
        name: "get_activity", scope: All, effect: Read,
        args: ActivityRef, returns: "ActivityRow",
        signature: &[("id", "ActivityId", true)],
        run: get_activity,
    },
    command! {
        name: "activity_kept", scope: All, effect: Read,
        args: Nothing, returns: "ActivityKept", signature: &[],
        run: activity_kept,
    },
    command! {
        name: "keep_activity", scope: All, effect: Destructive,
        unrecorded: "it is a security row",
        // Says itself on the page, as a row about security.
        unannounced: true,
        args: KeepActivity, returns: "ActivityKept",
        signature: &[("days", "number | null", false)],
        run: keep_activity,
    },
    command! {
        name: "clear_activity", scope: All, effect: Destructive,
        unrecorded: "it is a security row",
        unannounced: true,
        args: Nothing, returns: "number", signature: &[],
        run: clear_activity,
    },
];
