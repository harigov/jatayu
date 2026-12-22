//! Stocks over a real SQLite backend: the two records that must not
//! overwrite each other, what goes when a stock changes or is deleted, the
//! prices key, and shares in the net worth.

mod support;
use support::vault;

use jatayu_core::money::AccountKind;
use jatayu_core::money::stocks::{DayPrice, MAX_STOCKS, Stock, StockInput, StockPrices};
use jatayu_core::{BankAccount, Error, Vault};
use jiff::ToSpan;
use jiff::civil::Date;

/// A share, and a dollar, in the units stocks are kept in.
const ONE: i64 = 1_000_000;
const USD: i64 = 10_000;

fn watched(vault: &Vault, symbol: &str) -> Stock {
    vault.put_stock(&StockInput { symbol: symbol.into(), ..Default::default() }).unwrap()
}

/// What the edit form would send back for `stock`.
fn form(stock: &Stock) -> StockInput {
    StockInput {
        id: Some(stock.id),
        symbol: stock.symbol.clone(),
        exchange: stock.exchange.clone(),
        name: stock.name.clone(),
        currency: stock.currency.clone(),
        shares: stock.shares,
        cost: stock.cost,
        held_since: stock.held_since,
        held_in: stock.held_in,
        alert_above: stock.alert_above,
        alert_below: stock.alert_below,
        follow_earnings: stock.follow_earnings,
    }
}

fn price(vault: &Vault, stock: &Stock, closes: &[(Date, i64)]) -> StockPrices {
    let mut prices = StockPrices::new(stock.id);
    prices.closes = closes.iter().map(|&(day, close)| DayPrice { day, close }).collect();
    vault.save_stock_prices(&prices).unwrap();
    prices
}

/// `shares` of `symbol` in dollars, held since `since`.
fn owned(vault: &Vault, symbol: &str, shares: i64, since: Date) -> Stock {
    vault
        .put_stock(&StockInput {
            symbol: symbol.into(),
            currency: "USD".into(),
            shares: Some(shares),
            held_since: Some(since),
            ..Default::default()
        })
        .unwrap()
}

#[test]
fn a_price_that_arrives_and_a_persons_edit_do_not_undo_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let stock = watched(&vault, "aapl");
    assert_eq!(stock.symbol, "AAPL");

    // The refresher read the stock before the person typed a share count.
    let mut edit = form(&stock);
    edit.shares = Some(3 * ONE);
    vault.put_stock(&edit).unwrap();
    let prices = price(&vault, &stock, &[(vault.today(), 100 * USD)]);
    assert_eq!(vault.stock(stock.id).unwrap().shares, Some(3 * ONE));

    // And an edit leaves the closes alone.
    edit.cost = Some(25_000);
    vault.put_stock(&edit).unwrap();
    assert_eq!(vault.stock_prices(stock.id).unwrap().unwrap().closes, prices.closes);
}

#[test]
fn another_symbol_or_exchange_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut stock = watched(&vault, "AAPL");

    // What the refresher fills in is not a move.
    stock.exchange = "XNGS".into();
    stock.name = "Apple Inc.".into();
    stock.currency = "USD".into();
    stock.cik = Some(320_193);
    let stock = vault.save_stock(&stock).unwrap();
    price(&vault, &stock, &[(vault.today(), 100 * USD)]);
    let kept = vault
        .put_stock(&StockInput { id: Some(stock.id), symbol: "aapl".into(), ..Default::default() })
        .unwrap();
    assert_eq!((kept.name.as_str(), kept.exchange.as_str()), ("Apple Inc.", "XNGS"));
    assert_eq!(kept.cik, Some(320_193));
    assert!(vault.stock_prices(stock.id).unwrap().is_some());

    for (symbol, exchange) in [("AAPL", "XLON"), ("MSFT", "")] {
        price(&vault, &stock, &[(vault.today(), 100 * USD)]);
        let moved = vault
            .put_stock(&StockInput {
                id: Some(stock.id),
                symbol: symbol.into(),
                exchange: exchange.into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!((moved.name.as_str(), moved.currency.as_str(), moved.cik), ("", "", None));
        assert_eq!(moved.exchange, exchange);
        assert!(vault.stock_prices(stock.id).unwrap().is_none(), "{symbol} {exchange}");
    }
}

#[test]
fn a_deleted_stock_takes_its_prices_and_a_late_refresh_does_not_bring_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let stock = watched(&vault, "AAPL");
    let prices = price(&vault, &stock, &[(vault.today(), 100 * USD)]);

    vault.delete_stock(stock.id).unwrap();
    assert!(vault.stocks().unwrap().is_empty());
    assert!(vault.stock_prices(stock.id).unwrap().is_none());

    vault.save_stock_prices(&prices).unwrap();
    assert!(vault.stock_prices(stock.id).unwrap().is_none());
    vault.delete_stock(stock.id).unwrap();
}

#[test]
fn changing_an_alert_lets_it_be_said_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut input = StockInput {
        symbol: "AAPL".into(),
        alert_above: Some(200 * USD),
        alert_below: Some(50 * USD),
        ..Default::default()
    };
    let stock = vault.put_stock(&input).unwrap();
    let mut prices = price(&vault, &stock, &[(vault.today(), 100 * USD)]);
    prices.told_above = Some(200 * USD);
    prices.told_below = Some(50 * USD);
    vault.save_stock_prices(&prices).unwrap();

    input.id = Some(stock.id);
    input.alert_above = Some(210 * USD);
    vault.put_stock(&input).unwrap();
    let after = vault.stock_prices(stock.id).unwrap().unwrap();
    assert_eq!((after.told_above, after.told_below), (None, Some(50 * USD)));
    assert_eq!(after.closes, prices.closes);
}

#[test]
fn the_list_refuses_a_twin_a_stranger_and_one_too_many() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    watched(&vault, "AAPL");
    let again = StockInput { symbol: " aapl ".into(), ..Default::default() };
    assert!(matches!(vault.put_stock(&again), Err(Error::Invalid(_))));
    let nowhere = StockInput {
        symbol: "MSFT".into(),
        held_in: Some(jatayu_core::BankAccountId::new()),
        ..Default::default()
    };
    assert!(matches!(vault.put_stock(&nowhere), Err(Error::Invalid(_))));
    assert_eq!(vault.stocks().unwrap().len(), 1);

    for n in 1..MAX_STOCKS {
        watched(&vault, &format!("S{n}"));
    }
    let extra = StockInput { symbol: "ONEMORE".into(), ..Default::default() };
    assert!(matches!(vault.put_stock(&extra), Err(Error::Invalid(_))));
    // A full list can still be edited.
    let first = vault.stocks().unwrap().remove(0);
    vault.put_stock(&form(&first)).unwrap();
}

#[test]
fn the_prices_key_is_trimmed_hinted_and_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    assert!(!vault.prices_setup().unwrap().configured);
    assert!(vault.prices_access().unwrap().is_none());

    for bad in ["", "short", "two words here", &"k".repeat(201)] {
        assert!(vault.set_prices_key(bad).is_err(), "{bad:?}");
    }
    vault.set_prices_key("  abcdef0123456789WXYZ\n").unwrap();
    assert_eq!(vault.prices_access().unwrap().unwrap().0, "abcdef0123456789WXYZ");
    let setup = vault.prices_setup().unwrap();
    assert_eq!((setup.configured, setup.key_hint.as_str()), (true, "WXYZ"));

    vault.clear_prices_key().unwrap();
    assert!(vault.prices_access().unwrap().is_none());
}

fn brokerage(vault: &Vault, balance: i64) -> BankAccount {
    let mut account =
        vault.create_manual_account("Brokerage", AccountKind::Investment, "USD").unwrap();
    account.balance = Some(balance);
    vault.save_bank_account(&account).unwrap();
    account
}

#[test]
fn net_worth_counts_shares_no_account_already_does() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let today = vault.today();
    let before = today.saturating_sub(2.days());
    let account = brokerage(&vault, 500_000);
    let without = vault.money_net_worth(before, today).unwrap();

    // Watched, and owned but not priced yet: nothing changes.
    let watched = watched(&vault, "SAP");
    price(&vault, &watched, &[(before, 100 * USD)]);
    let stock = owned(&vault, "AAPL", 2 * ONE, before);
    assert_eq!(vault.money_net_worth(before, today).unwrap(), without);

    price(&vault, &stock, &[(before, 100 * USD), (today, 150 * USD)]);
    let points = vault.money_net_worth(before, today).unwrap();
    assert_eq!(points.first().map(|p| (p.day, p.assets)), Some((before, 20_000)));
    assert_eq!(points.last().map(|p| (p.day, p.assets)), Some((today, 530_000)));
    assert_eq!(points.len(), 3);

    // Said to be in the brokerage, they are in its balance already.
    let mut edit = form(&stock);
    edit.held_in = Some(account.id);
    vault.put_stock(&edit).unwrap();
    assert_eq!(vault.money_net_worth(before, today).unwrap(), without);
    assert_eq!(vault.portfolio().unwrap().value, 30_000, "still in the portfolio");

    // The account gone, they count here again, and the form that still names
    // it can be saved.
    vault.delete_bank_account(account.id).unwrap();
    let points = vault.money_net_worth(before, today).unwrap();
    assert_eq!(points.last().map(|p| p.assets), Some(30_000));
    assert_eq!(vault.put_stock(&edit).unwrap().held_in, None);
}

#[test]
fn a_stock_added_today_with_no_day_said_counts_today() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let today = vault.today();
    let stock = vault
        .put_stock(&StockInput {
            symbol: "AAPL".into(),
            currency: "USD".into(),
            shares: Some(ONE),
            ..Default::default()
        })
        .unwrap();
    price(&vault, &stock, &[(today.saturating_sub(5.days()), 100 * USD)]);
    let history = vault.portfolio_history(today.saturating_sub(5.days()), today).unwrap();
    assert_eq!(history.iter().map(|p| (p.day, p.value)).collect::<Vec<_>>(), vec![(today, 10_000)]);
}
