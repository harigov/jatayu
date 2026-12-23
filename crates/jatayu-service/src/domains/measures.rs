//! What is measured, and what it came to: the catalogue, points and their
//! summaries, for every app's numbers alike.
//!
//! Scoped to Trackers, and to whatever else a number is of: `Ctx::access`
//! says which domains the caller may read, and the vault leaves the rest out.

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::{Service, blocking};
use jatayu_core::measure::{self, Bucket, MeasureEntry, Point, PointQuery, Summary};
use jatayu_core::plan::MeasuredTarget;
use serde::Deserialize;
use std::sync::Arc;

use super::Nothing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Points {
    pub query: PointQuery,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summarise {
    pub query: PointQuery,
    pub bucket: Bucket,
}

/// Every measure this caller may read.
async fn list_measures(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MeasureEntry>> {
    let _ = svc.require()?;
    let access = ctx.access();
    Ok(measure::catalogue().iter().filter(|m| access.measure(m)).map(|m| m.entry()).collect())
}

/// Every point there is for some trackers and measures, oldest first.
async fn measure_points(svc: Arc<Service>, ctx: Ctx, args: Points) -> CommandResult<Vec<Point>> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.measured(&ctx.access(), &args.query)?)).await
}

/// The same points as one number a day, a week or a month. Worked out here
/// and never kept.
async fn measure_summary(
    svc: Arc<Service>,
    ctx: Ctx,
    args: Summarise,
) -> CommandResult<Vec<Summary>> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.measure_summary(&ctx.access(), &args.query, args.bucket)?)).await
}

/// Where every goal's target on a measured tracker stands. The interface
/// works the others out from their days; these need every point.
async fn measured_targets(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MeasuredTarget>> {
    let vault = svc.require()?;
    let today = svc.today();
    blocking(move || Ok(vault.measured_targets(&ctx.access(), today)?)).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "list_measures", scope: Trackers, effect: Read,
        args: Nothing, returns: "MeasureEntry[]", signature: &[],
        run: list_measures,
    },
    command! {
        name: "measure_points", scope: Trackers, effect: Read,
        args: Points, returns: "Point[]",
        signature: &[("query", "PointQuery", true)],
        run: measure_points,
    },
    command! {
        name: "measure_summary", scope: Trackers, effect: Read,
        args: Summarise, returns: "MeasureSummary[]",
        signature: &[("query", "PointQuery", true), ("bucket", "MeasureBucket", true)],
        run: measure_summary,
    },
    command! {
        name: "measured_targets", scope: Trackers, effect: Read,
        args: Nothing, returns: "MeasuredTarget[]", signature: &[],
        run: measured_targets,
    },
];
