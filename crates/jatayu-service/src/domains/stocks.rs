//! The stocks' commands: the list, adding and changing one, its prices, the
//! price provider's key, and who the SEC is told is asking for results.

use std::sync::Arc;

use jatayu_core::activity::SecurityEvent;
use jatayu_core::id::StockId;
use jatayu_core::money::stocks::{
    DayPrice, Portfolio, PortfolioPoint, PricesSetup, Stock, StockInput,
};
use jiff::ToSpan;
use serde::Deserialize;

use super::Nothing;
use super::money::{civil_day, more_than_ten_years};
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::money::prices::{self, SymbolMatch};
use crate::service::Service;
use crate::{money, news};

/// Longest words a symbol search carries.
const MAX_SEARCH: usize = 60;
/// Longest key taken; Twelve Data's are 32 characters.
const MAX_KEY: usize = 200;
/// Most days of closes one chart asks for.
const MAX_DAYS: u32 = 3_660;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveStock {
    pub stock: StockInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockRef {
    pub id: StockId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub id: StockId,
    pub days: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    pub from: String,
    pub to: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    pub query: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub contact: String,
}

async fn stocks(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<Portfolio> {
    svc.on_vault(|vault| vault.portfolio()).await
}

async fn save_stock(svc: Arc<Service>, _ctx: Ctx, args: SaveStock) -> CommandResult<Stock> {
    let saved = svc.on_vault(move |vault| vault.put_stock(&args.stock)).await?;
    money::stocks::wake(&svc);
    sync_results(&svc).await;
    Ok(saved)
}

async fn delete_stock(svc: Arc<Service>, _ctx: Ctx, args: StockRef) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_stock(args.id)).await?;
    sync_results(&svc).await;
    Ok(())
}

/// Bring the Feed's company results into line after a change to the stocks.
/// The change is already stored, so a problem here is logged, not answered.
async fn sync_results(svc: &Arc<Service>) {
    if let Err(e) = news::earnings::sync_source(svc).await {
        tracing::warn!(code = %e.code, "could not bring company results into line");
    }
}

async fn stock_history(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: History,
) -> CommandResult<Vec<DayPrice>> {
    let days = i64::from(args.days.clamp(1, MAX_DAYS));
    let from = svc.today().saturating_sub(days.days());
    svc.on_vault(move |vault| vault.stock_history(args.id, from)).await
}

async fn portfolio_history(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Range,
) -> CommandResult<Vec<PortfolioPoint>> {
    let (from, to) = (civil_day(&args.from)?, civil_day(&args.to)?);
    if from > to || more_than_ten_years(from, to) {
        return Err(CommandError::new(codes::INVALID, "ask for ten years or less, in order"));
    }
    svc.on_vault(move |vault| vault.portfolio_history(from, to)).await
}

async fn refresh_stocks(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<()> {
    money::stocks::refresh_now(&svc, Vec::new()).await
}

async fn search_symbols(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Search,
) -> CommandResult<Vec<SymbolMatch>> {
    let query = args.query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if query.len() > MAX_SEARCH {
        return Err(CommandError::new(codes::INVALID, "a few letters are enough"));
    }
    let key = svc.on_vault(|vault| vault.prices_access()).await?;
    prices::search(key.as_ref(), &query).await
}

async fn prices_setup(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<PricesSetup> {
    svc.on_vault(|vault| vault.prices_setup()).await
}

async fn save_prices_key(svc: Arc<Service>, ctx: Ctx, args: Key) -> CommandResult<PricesSetup> {
    if args.key.len() > MAX_KEY {
        return Err(CommandError::new(codes::INVALID, "that does not look like a key"));
    }
    let (had, setup) = svc
        .on_vault(move |vault| {
            let had = vault.prices_setup()?.configured;
            vault.set_prices_key(&args.key)?;
            Ok((had, vault.prices_setup()?))
        })
        .await?;
    let event = match had {
        true => SecurityEvent::ConnectionChanged,
        false => SecurityEvent::ConnectionAdded,
    };
    crate::activity::note_security(&svc, &ctx, event, "Twelve Data", true);
    money::stocks::wake(&svc);
    Ok(setup)
}

async fn clear_prices_key(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<()> {
    let had = svc
        .on_vault(|vault| {
            let had = vault.prices_setup()?.configured;
            vault.clear_prices_key()?;
            Ok(had)
        })
        .await?;
    if had {
        crate::activity::note_security(
            &svc,
            &ctx,
            SecurityEvent::ConnectionRemoved,
            "Twelve Data",
            true,
        );
    }
    Ok(())
}

async fn results_contact(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<String> {
    svc.on_vault(|vault| vault.results_contact()).await
}

async fn save_results_contact(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Contact,
) -> CommandResult<String> {
    let contact = svc
        .on_vault(move |vault| {
            vault.set_results_contact(&args.contact)?;
            vault.results_contact()
        })
        .await?;
    // Asked again now, since the last turn may have been refused for want of
    // it. Stored already, so a problem here is logged, not answered.
    if !contact.is_empty()
        && let Err(e) = news::earnings::ask_again(&svc).await
    {
        tracing::warn!(code = %e.code, "could not ask for company results again");
    }
    Ok(contact)
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "stocks", scope: Money, effect: Read,
        args: Nothing, returns: "Portfolio", signature: &[],
        run: stocks,
    },
    command! {
        name: "save_stock", scope: Money, effect: Write,
        change: Stock / Updated,
        args: SaveStock, returns: "Stock",
        signature: &[("stock", "StockInput", true)],
        run: save_stock,
    },
    command! {
        name: "delete_stock", scope: Money, effect: Destructive,
        change: Stock / Deleted,
        id: |a: &StockRef| Some(a.id.to_string()),
        records: Says("Removed a stock"),
        args: StockRef, returns: "void",
        signature: &[("id", "StockId", true)],
        run: delete_stock,
    },
    command! {
        name: "stock_history", scope: Money, effect: Read,
        args: History, returns: "DayPrice[]",
        signature: &[("id", "StockId", true), ("days", "number", true)],
        run: stock_history,
    },
    command! {
        name: "portfolio_history", scope: Money, effect: Read,
        args: Range, returns: "PortfolioPoint[]",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: portfolio_history,
    },
    command! {
        name: "refresh_stocks", scope: Money, effect: Write,
        change: Stock / Updated,
        args: Nothing, returns: "void", signature: &[],
        run: refresh_stocks,
    },
    command! {
        name: "search_symbols", scope: Money, effect: Read,
        args: Search, returns: "SymbolMatch[]",
        signature: &[("query", "string", true)],
        run: search_symbols,
    },
    // The key is set with the whole vault, not `money` alone, for the reason
    // the Plaid keys are.
    command! {
        name: "prices_setup", scope: Money, effect: Read,
        args: Nothing, returns: "PricesSetup", signature: &[],
        run: prices_setup,
    },
    command! {
        name: "save_prices_key", scope: All, effect: Write,
        change: Settings / Updated,
        sensitive: true,
        args: Key, returns: "PricesSetup",
        signature: &[("key", "string", true)],
        run: save_prices_key,
    },
    command! {
        name: "clear_prices_key", scope: All, effect: Destructive,
        change: Settings / Updated,
        sensitive: true,
        unrecorded: "it is a security row",
        args: Nothing, returns: "void", signature: &[],
        run: clear_prices_key,
    },
    command! {
        name: "results_contact", scope: Money, effect: Read,
        args: Nothing, returns: "string", signature: &[],
        run: results_contact,
    },
    command! {
        name: "save_results_contact", scope: All, effect: Write,
        change: Stock / Updated,
        sensitive: true,
        args: Contact, returns: "string",
        signature: &[("contact", "string", true)],
        run: save_results_contact,
    },
];
