//! The commands behind Money's cards: subscriptions, and the reports the
//! charts draw. The month, cash flow and net worth are `domains::money`'s.

use std::sync::Arc;

use jatayu_core::money::report::{CategoryMonth, DaySpend, MerchantSpend};
use jatayu_core::money::subscriptions::{SubscriptionReport, SubscriptionVerdict};
use serde::Deserialize;

use super::Nothing;
use super::money::{civil_day, month_start, more_than_ten_years};
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::Service;

/// Most months the category chart draws.
const MAX_MONTHS: u32 = 36;
/// Most payees one list names.
const MAX_MERCHANTS: u32 = 100;
/// Longest subscription key taken.
const MAX_KEY: usize = 500;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    pub from: String,
    pub to: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Merchants {
    pub from: String,
    pub to: String,
    pub limit: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryMonths {
    pub end: String,
    pub months: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub key: String,
    #[serde(default)]
    pub verdict: Option<SubscriptionVerdict>,
    /// The day it was said: today when left out. An undo sends the first.
    #[serde(default)]
    pub on: Option<String>,
}

/// Two days, in order and no more than ten years apart.
fn range(from: &str, to: &str) -> CommandResult<(jiff::civil::Date, jiff::civil::Date)> {
    let (from, to) = (civil_day(from)?, civil_day(to)?);
    if from > to {
        return Err(CommandError::new(codes::INVALID, "the start comes after the end"));
    }
    if more_than_ten_years(from, to) {
        return Err(CommandError::new(codes::INVALID, "ask for ten years or less"));
    }
    Ok((from, to))
}

async fn money_subscriptions(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<SubscriptionReport> {
    let today = svc.today();
    svc.on_vault(move |vault| vault.money_subscriptions(today)).await
}

async fn mark_subscription(svc: Arc<Service>, _ctx: Ctx, args: Mark) -> CommandResult<()> {
    if args.key.len() > MAX_KEY {
        return Err(CommandError::new(codes::INVALID, "that names no subscription"));
    }
    let on = args.on.as_deref().map(civil_day).transpose()?;
    let today = svc.today();
    svc.on_vault(move |vault| vault.mark_subscription(&args.key, args.verdict, on, today)).await
}

async fn money_daily(svc: Arc<Service>, _ctx: Ctx, args: Range) -> CommandResult<Vec<DaySpend>> {
    let (from, to) = range(&args.from, &args.to)?;
    svc.on_vault(move |vault| vault.money_daily(from, to)).await
}

async fn money_merchants(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Merchants,
) -> CommandResult<Vec<MerchantSpend>> {
    let (from, to) = range(&args.from, &args.to)?;
    let limit = args.limit.clamp(1, MAX_MERCHANTS);
    svc.on_vault(move |vault| vault.money_merchants(from, to, limit)).await
}

async fn money_category_months(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: CategoryMonths,
) -> CommandResult<Vec<CategoryMonth>> {
    let end = month_start(&args.end)?;
    let months = args.months.clamp(1, MAX_MONTHS);
    svc.on_vault(move |vault| vault.money_category_months(end, months)).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "money_subscriptions", scope: Money, effect: Read,
        args: Nothing, returns: "SubscriptionReport", signature: &[],
        run: money_subscriptions,
    },
    command! {
        name: "mark_subscription", scope: Money, effect: Write,
        change: Subscription / Updated,
        args: Mark, returns: "void",
        signature: &[
            ("key", "string", true),
            ("verdict", "SubscriptionVerdict | null", false),
            ("on", "string | null", false),
        ],
        run: mark_subscription,
    },
    command! {
        name: "money_daily", scope: Money, effect: Read,
        args: Range, returns: "DaySpend[]",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: money_daily,
    },
    command! {
        name: "money_merchants", scope: Money, effect: Read,
        args: Merchants, returns: "MerchantSpend[]",
        signature: &[("from", "string", true), ("to", "string", true), ("limit", "number", true)],
        run: money_merchants,
    },
    command! {
        name: "money_category_months", scope: Money, effect: Read,
        args: CategoryMonths, returns: "CategoryMonth[]",
        signature: &[("end", "string", true), ("months", "number", true)],
        run: money_category_months,
    },
];
