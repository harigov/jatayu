//! Stocks: the book, the prices beside it, and what they come to. See
//! [`crate::money::stocks`].
//!
//! No write here calls `wrote()`: neither record has a `RecordKind`, and the
//! commands that change them declare their own change, as the pages of cards'
//! do.

use super::Vault;
use crate::error::{Error, Result};
use crate::id::StockId;
use crate::money::report;
use crate::money::stocks::{
    self, DayPrice, MAX_STOCKS, PRICES_KEY_OWNER_ID, PRICES_KEY_OWNER_KIND, Portfolio,
    PortfolioPoint, PricesKey, PricesSetup, Stock, StockBook, StockInput, StockPrices,
};
use jiff::Timestamp;
use jiff::civil::Date;

/// How long a price provider's key may be. Twelve Data's are 32 characters.
const KEY_LENGTH: std::ops::RangeInclusive<usize> = 8..=200;

/// The longest contact address taken.
const MAX_CONTACT: usize = 120;

/// One address, of what a header can carry: it goes out in a `User-Agent`.
fn is_contact(text: &str) -> bool {
    text.len() <= MAX_CONTACT
        && text.bytes().all(|b| b.is_ascii_graphic())
        && text
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && !host.is_empty() && !host.contains('@'))
}

impl Vault {
    /// Every stock, in the order they were added.
    pub fn stocks(&self) -> Result<Vec<Stock>> {
        Ok(self.with_money(|m| m.stock_book())?.unwrap_or_default().stocks)
    }

    pub fn stock(&self, id: StockId) -> Result<Stock> {
        self.stocks()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| Error::NotFound { kind: StockId::KIND, id: id.to_string() })
    }

    /// Read the book, change it with `change`, and save it, with no other
    /// such change in between. Saves only when `change` changed something.
    pub fn update_stock_book<T>(
        &self,
        change: impl FnOnce(&mut StockBook) -> Result<T>,
    ) -> Result<T> {
        let _writing =
            self.edit_locks.stocks.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        let mut book = self.with_money(|m| m.stock_book())?.unwrap_or_default();
        let before = book.clone();
        let out = change(&mut book)?;
        if book != before {
            self.with_money(|m| m.put_stock_book(&book))?;
        }
        Ok(out)
    }

    /// Add or change a stock from what a person typed: a new record, or the
    /// stored one with these fields put over it. A changed symbol or
    /// exchange is another company, so its prices, `cik`, `name` and
    /// `currency` are not carried over unless `input` names them.
    pub fn put_stock(&self, input: &StockInput) -> Result<Stock> {
        self.update_stock_book(|book| {
            let stored = match input.id {
                Some(id) => {
                    Some(book.stocks.iter().find(|s| s.id == id).cloned().ok_or_else(|| {
                        Error::NotFound { kind: StockId::KIND, id: id.to_string() }
                    })?)
                }
                None => None,
            };
            let symbol = input.symbol.trim().to_ascii_uppercase();
            let exchange = input.exchange.trim().to_ascii_uppercase();
            // An exchange left out is "as it was", not a move: the refresher
            // fills it in, and a form that never showed it sends none.
            let moved = stored.as_ref().is_some_and(|s| {
                s.symbol != symbol || (!exchange.is_empty() && s.exchange != exchange)
            });
            let mut stock = stored.clone().unwrap_or_else(|| Stock::new(""));
            stock.symbol = symbol;
            if moved {
                stock.cik = None;
            }
            if moved || !exchange.is_empty() {
                stock.exchange = exchange;
            }
            if moved || !input.name.trim().is_empty() {
                stock.name = input.name.clone();
            }
            if moved || !input.currency.trim().is_empty() {
                stock.currency = input.currency.clone();
            }
            stock.shares = input.shares;
            stock.cost = input.cost;
            stock.held_since = input.held_since;
            stock.held_in = match input.held_in {
                None => None,
                Some(account) => match self.bank_account(account) {
                    Ok(_) => Some(account),
                    // The account it was in has since been deleted: a form
                    // sending it back must not stop every other edit.
                    Err(Error::NotFound { .. })
                        if stored.as_ref().is_some_and(|s| s.held_in == Some(account)) =>
                    {
                        None
                    }
                    Err(Error::NotFound { .. }) => {
                        return Err(Error::Invalid("there is no such account".into()));
                    }
                    Err(e) => return Err(e),
                },
            };
            stock.alert_above = input.alert_above;
            stock.alert_below = input.alert_below;
            stock.follow_earnings = input.follow_earnings;
            self.store_stock(book, stock, moved)
        })
    }

    /// Add a stock, or replace the one with its id. Tidied and checked by
    /// [`crate::money::stocks::validate`]; refuses a second stock with the
    /// same symbol and exchange, and a book already full. Answers what was
    /// stored.
    pub fn save_stock(&self, stock: &Stock) -> Result<Stock> {
        self.update_stock_book(|book| {
            // Filling in an exchange that was blank is not a move.
            let moved = book.stocks.iter().find(|s| s.id == stock.id).is_some_and(|old| {
                old.symbol != stock.symbol.trim().to_ascii_uppercase()
                    || (!old.exchange.is_empty()
                        && old.exchange != stock.exchange.trim().to_ascii_uppercase())
            });
            self.store_stock(book, stock.clone(), moved)
        })
    }

    /// The one way a stock gets into the book, inside
    /// [`Vault::update_stock_book`] so the price row is changed under the
    /// same lock. `moved` says it is now another company's, whose old prices
    /// must go.
    fn store_stock(&self, book: &mut StockBook, mut stock: Stock, moved: bool) -> Result<Stock> {
        stocks::validate(&mut stock)?;
        let at = book.stocks.iter().position(|s| s.id == stock.id);
        let old = at.map(|i| &book.stocks[i]);
        let renamed = old.is_none_or(|o| o.symbol != stock.symbol || o.exchange != stock.exchange);
        // Only when the pair is new to this stock, so two that came to share
        // one by the refresher filling an exchange can still be edited.
        if renamed
            && book.stocks.iter().any(|s| {
                s.id != stock.id && s.symbol == stock.symbol && s.exchange == stock.exchange
            })
        {
            return Err(Error::Invalid(format!("{} is already on the list", stock.symbol)));
        }
        if old.is_none() && book.stocks.len() >= MAX_STOCKS {
            return Err(Error::Invalid(format!("at most {MAX_STOCKS} stocks can be followed")));
        }
        stock.updated_at = Timestamp::now();
        if let Some(old) = old {
            stock.created_at = old.created_at;
            if moved {
                self.with_money(|m| m.delete_stock_prices(stock.id))?;
            } else {
                let above = old.alert_above != stock.alert_above;
                let below = old.alert_below != stock.alert_below;
                if (above || below)
                    && let Some(mut prices) = self.stock_prices(stock.id)?
                {
                    if above {
                        prices.told_above = None;
                    }
                    if below {
                        prices.told_below = None;
                    }
                    self.with_money(|m| m.put_stock_prices(&prices))?;
                }
            }
        }
        match at {
            Some(i) => book.stocks[i] = stock.clone(),
            None => book.stocks.push(stock.clone()),
        }
        Ok(stock)
    }

    /// Forget a stock and its prices. One that is not there is not an error.
    pub fn delete_stock(&self, id: StockId) -> Result<()> {
        self.update_stock_book(|book| {
            book.stocks.retain(|s| s.id != id);
            Ok(())
        })?;
        self.with_money(|m| m.delete_stock_prices(id))
    }

    /// `None` for a stock nobody has priced.
    pub fn stock_prices(&self, id: StockId) -> Result<Option<StockPrices>> {
        self.with_money(|m| m.stock_prices(id))
    }

    /// The refresher's write. Skipped, without an error, for a stock deleted
    /// while its price was being fetched.
    pub fn save_stock_prices(&self, prices: &StockPrices) -> Result<()> {
        // Held across the look and the write, so a delete cannot slip between
        // them and have its price row brought back.
        let _writing =
            self.edit_locks.stocks.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        if !self.stocks()?.iter().any(|s| s.id == prices.stock_id) {
            return Ok(());
        }
        self.with_money(|m| m.put_stock_prices(prices))
    }

    /// Every stock with its prices, for the pure functions in
    /// [`crate::money::stocks`].
    pub fn priced_stocks(&self) -> Result<Vec<(Stock, Option<StockPrices>)>> {
        self.stocks()?
            .into_iter()
            .map(|s| {
                let prices = self.stock_prices(s.id)?;
                Ok((s, prices))
            })
            .collect()
    }

    /// The list with its totals, in Money's main currency.
    pub fn portfolio(&self) -> Result<Portfolio> {
        let currency = self.with_money(|m| Ok(report::main_currency(&m.list_accounts()?)))?;
        Ok(stocks::portfolio(&currency, &self.priced_stocks()?))
    }

    /// One stock's closes from `from` on.
    pub fn stock_history(&self, id: StockId, from: Date) -> Result<Vec<DayPrice>> {
        self.stock(id)?;
        Ok(self
            .stock_prices(id)?
            .map(|p| p.closes.into_iter().filter(|c| c.day >= from).collect())
            .unwrap_or_default())
    }

    /// What everything owned came to, day by day.
    pub fn portfolio_history(&self, from: Date, to: Date) -> Result<Vec<PortfolioPoint>> {
        let currency = self.with_money(|m| Ok(report::main_currency(&m.list_accounts()?)))?;
        Ok(stocks::history(&currency, &self.owned_stocks()?, from, to, |_| true))
    }

    /// The stocks owned, with their prices, for a history. One with no day
    /// said is given the day it was added as the person's clock had it, so a
    /// stock typed in this evening counts today and not from tomorrow.
    pub(super) fn owned_stocks(&self) -> Result<Vec<(Stock, Option<StockPrices>)>> {
        let zone = self.zone();
        self.stocks()?
            .into_iter()
            .filter(Stock::is_held)
            .map(|mut s| {
                s.held_since.get_or_insert_with(|| s.created_at.to_zoned(zone.clone()).date());
                let prices = self.stock_prices(s.id)?;
                Ok((s, prices))
            })
            .collect()
    }

    // ---- the provider's key ----------------------------------------------

    /// What the interface may know about the price provider's key.
    pub fn prices_setup(&self) -> Result<PricesSetup> {
        Ok(match self.prices_access()? {
            Some(PricesKey(key)) => {
                let chars: Vec<char> = key.chars().collect();
                let key_hint = chars[chars.len().saturating_sub(4)..].iter().collect();
                PricesSetup { configured: true, key_hint }
            }
            None => PricesSetup { configured: false, key_hint: String::new() },
        })
    }

    /// Store the key, trimmed, replacing any before.
    pub fn set_prices_key(&self, key: &str) -> Result<()> {
        self.writable()?;
        let key = key.trim();
        // It goes out in a header, so nothing a header cannot carry.
        if !KEY_LENGTH.contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Invalid("that does not look like a Twelve Data key".into()));
        }
        self.with_secrets(|s| {
            s.put_secret(PRICES_KEY_OWNER_KIND, PRICES_KEY_OWNER_ID, key.as_bytes())
        })
    }

    /// Forget the key. Stocks stay, at the last price they had.
    pub fn clear_prices_key(&self) -> Result<()> {
        self.writable()?;
        self.with_secrets(|s| s.delete_secret(PRICES_KEY_OWNER_KIND, PRICES_KEY_OWNER_ID))
    }

    /// The key, whole: the one door, which only code about to ask the
    /// provider goes through. `None` when none is set.
    pub fn prices_access(&self) -> Result<Option<PricesKey>> {
        let bytes =
            self.with_secrets(|s| s.get_secret(PRICES_KEY_OWNER_KIND, PRICES_KEY_OWNER_ID))?;
        bytes
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map(PricesKey)
                    // A fixed message: the bytes are the key.
                    .map_err(|_| Error::Invalid("the stored prices key could not be read".into()))
            })
            .transpose()
    }

    // ---- who is asking the SEC --------------------------------------------

    /// The contact address sent with requests for company results. Empty
    /// when none was given.
    pub fn results_contact(&self) -> Result<String> {
        Ok(self.with_money(|m| m.stock_book())?.unwrap_or_default().results_contact)
    }

    /// Store the contact address, trimmed; empty forgets it.
    pub fn set_results_contact(&self, contact: &str) -> Result<()> {
        let contact = contact.trim();
        if !contact.is_empty() && !is_contact(contact) {
            // A fixed message: what was typed is the person's.
            return Err(Error::Invalid("give one email address, with no spaces".into()));
        }
        self.update_stock_book(|book| {
            book.results_contact = contact.to_string();
            Ok(())
        })
    }
}

#[cfg(test)]
mod contact_tests {
    use super::is_contact;

    #[test]
    fn a_contact_is_one_address_a_header_can_carry() {
        assert!(is_contact("someone@example.com"));
        let long = format!("{}@example.com", "a".repeat(120));
        for bad in [
            "someone",
            "@example.com",
            "someone@",
            "a@b@c",
            "some one@example.com",
            "someone@example.com\r\nX: y",
            "s\u{f6}meone@example.com",
            long.as_str(),
        ] {
            assert!(!is_contact(bad), "{bad:?}");
        }
    }
}
