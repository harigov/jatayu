//! Subscriptions, and the reports Money's cards draw. See
//! [`crate::money::subscriptions`] and [`crate::money::report`].

use super::Vault;
use crate::error::{Error, Result};
use crate::id::BankAccountId;
use crate::money::report::{self, CategoryMonth, DaySpend, MerchantSpend};
use crate::money::subscriptions::{
    self, MAX_MARKS, MAX_TOLD, SubscriptionBook, SubscriptionMark, SubscriptionNews,
    SubscriptionReport, SubscriptionVerdict,
};
use crate::money::{BankAccount, MoneyCategory, Txn};
use jiff::civil::Date;
use jiff::{Span, Timestamp};

/// How far back subscriptions are read.
const LOOKBACK_MONTHS: i64 = 26;

impl Vault {
    /// What has been said about subscriptions.
    pub fn subscription_book(&self) -> Result<SubscriptionBook> {
        Ok(self.with_money(|m| m.subscription_book())?.unwrap_or_default())
    }

    /// Every subscription as of `today`, over the last twenty-six months of
    /// accounts that are not hidden: long enough to see a yearly charge
    /// twice.
    pub fn money_subscriptions(&self, today: Date) -> Result<SubscriptionReport> {
        let book = self.subscription_book()?;
        let from = today.checked_sub(Span::new().months(LOOKBACK_MONTHS)).unwrap_or(today);
        let ledger = self.money_ledger(Some(from), None)?;
        let currency = report::main_currency(&ledger.accounts);
        Ok(subscriptions::report(&ledger.txns, &ledger.categories, &book, &currency, today))
    }

    /// Say what one is, or with `None` take back what was said. `key` must
    /// name one in today's report. `on` is the day it was said, today when
    /// `None`: an undo puts the first day back.
    pub fn mark_subscription(
        &self,
        key: &str,
        verdict: Option<SubscriptionVerdict>,
        on: Option<Date>,
        today: Date,
    ) -> Result<()> {
        let _writing = self.lock_subscriptions();
        self.writable()?;
        if !self.money_subscriptions(today)?.subscriptions.iter().any(|s| s.key == key) {
            return Err(Error::Invalid("that names no subscription".into()));
        }
        let on = on.unwrap_or(today);
        if on > today {
            return Err(Error::Invalid("that day has not come yet".into()));
        }
        let mut book = self.subscription_book()?;
        book.marks.retain(|m| m.key != key);
        if let Some(verdict) = verdict {
            book.marks.push(SubscriptionMark {
                key: key.to_string(),
                verdict,
                on,
                updated_at: Timestamp::now(),
            });
            keep_newest(&mut book.marks, MAX_MARKS);
        }
        self.with_money(|m| m.put_subscription_book(&book))
    }

    /// What is new about the subscriptions since the last call, and note it
    /// as told, in one step -- so two callers never both say it. The first
    /// call ever says nothing: see [`SubscriptionBook::primed`]. It does not
    /// prime while there are no transactions at all.
    pub fn take_subscription_news(&self, today: Date) -> Result<Vec<SubscriptionNews>> {
        let _writing = self.lock_subscriptions();
        self.writable()?;
        let mut book = self.subscription_book()?;
        if !book.primed && self.money_ledger(None, None)?.txns.is_empty() {
            return Ok(Vec::new());
        }
        let found = self.money_subscriptions(today)?;
        let mut news = subscriptions::news(&found, &book);
        news.retain(|n| subscriptions::still_news(n, today));
        let mut told: Vec<String> = news.iter().map(|n| n.id.clone()).collect();
        if !book.primed {
            // Everything found now is old news, a subscription that only
            // later looks recent included.
            told.extend(found.subscriptions.iter().map(|s| subscriptions::new_id(&s.key)));
            news.clear();
            book.primed = true;
        } else if told.is_empty() {
            return Ok(news);
        }
        for id in told {
            if !book.told.contains(&id) {
                book.told.push(id);
            }
        }
        keep_newest(&mut book.told, MAX_TOLD);
        self.with_money(|m| m.put_subscription_book(&book))?;
        Ok(news)
    }

    // ---- reports ---------------------------------------------------------

    /// Spending and income on each day of `from..=to`, every day present.
    pub fn money_daily(&self, from: Date, to: Date) -> Result<Vec<DaySpend>> {
        let ledger = self.money_ledger(Some(from), Some(to))?;
        let currency = report::main_currency(&ledger.accounts);
        Ok(report::daily(from, to, &currency, &ledger.txns, &ledger.categories, &ledger.accounts))
    }

    /// Who the most was spent with in `from..=to`, most first.
    pub fn money_merchants(&self, from: Date, to: Date, limit: u32) -> Result<Vec<MerchantSpend>> {
        let ledger = self.money_ledger(Some(from), Some(to))?;
        let currency = report::main_currency(&ledger.accounts);
        let mut found = report::merchants(
            from,
            to,
            &currency,
            &ledger.txns,
            &ledger.categories,
            &ledger.accounts,
        );
        found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(found)
    }

    /// Spending by category for each of the `months` months ending with
    /// `end`'s, oldest first. `months` is clamped to 1..=36.
    pub fn money_category_months(&self, end: Date, months: u32) -> Result<Vec<CategoryMonth>> {
        let last = end.first_of_month();
        let wanted: Vec<Date> = (0..months.clamp(1, 36))
            .rev()
            .filter_map(|back| last.checked_sub(Span::new().months(i64::from(back))).ok())
            .collect();
        let from = wanted.first().copied().unwrap_or(last);
        let ledger = self.money_ledger(Some(from), Some(end.last_of_month()))?;
        let currency = report::main_currency(&ledger.accounts);
        Ok(report::category_months(
            &wanted,
            &currency,
            &ledger.txns,
            &ledger.categories,
            &ledger.accounts,
        ))
    }

    fn lock_subscriptions(&self) -> std::sync::MutexGuard<'_, ()> {
        self.edit_locks.subscriptions.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The accounts that are not hidden, their transactions in the range, and
    /// the categories.
    fn money_ledger(&self, from: Option<Date>, to: Option<Date>) -> Result<Ledger> {
        self.with_money(|m| {
            let accounts: Vec<BankAccount> =
                m.list_accounts()?.into_iter().filter(|a| !a.hidden).collect();
            // The store reads an empty list of accounts as every account.
            let txns = if accounts.is_empty() {
                Vec::new()
            } else {
                let ids: Vec<BankAccountId> = accounts.iter().map(|a| a.id).collect();
                m.txns(&ids, from, to)?
            };
            Ok(Ledger { accounts, txns, categories: m.list_categories()? })
        })
    }
}

/// What a report is worked out from.
struct Ledger {
    accounts: Vec<BankAccount>,
    txns: Vec<Txn>,
    categories: Vec<MoneyCategory>,
}

/// Drop the oldest beyond `most`: both lists are kept newest last.
fn keep_newest<T>(list: &mut Vec<T>, most: usize) {
    let over = list.len().saturating_sub(most);
    list.drain(..over);
}
