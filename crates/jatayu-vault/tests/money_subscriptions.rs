//! Subscriptions over a real SQLite backend: what was said about them is
//! kept, news is told once, hidden accounts do not count, and a locked or
//! read-only vault says no.

mod support;
use support::vault;

use jatayu_core::money::subscriptions::{
    SubscriptionNewsKind, SubscriptionState, SubscriptionVerdict,
};
use jatayu_core::money::{AccountKind, NewTxn};
use jatayu_core::{BankAccount, Vault};
use jiff::civil::Date;

const TODAY: Date = Date::constant(2026, 11, 5);

fn account(vault: &Vault) -> BankAccount {
    vault.create_manual_account("Checking", AccountKind::Cash, "USD").unwrap()
}

/// One charge on the 3rd of each of `months` of 2026.
fn charges(
    vault: &Vault,
    account: &BankAccount,
    payee: &str,
    months: std::ops::RangeInclusive<i8>,
    amount: i64,
) {
    for month in months {
        vault
            .add_manual_transaction(&NewTxn {
                account_id: account.id,
                date: Date::constant(2026, month, 3),
                amount,
                payee: payee.into(),
                note: String::new(),
                category: None,
            })
            .unwrap();
    }
}

#[test]
fn a_mark_is_kept_and_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let account = account(&vault);
    charges(&vault, &account, "Box club", 6..=11, -1200);
    let state = || vault.money_subscriptions(TODAY).unwrap().subscriptions[0].state;
    let key = "box club|USD";

    vault.mark_subscription(key, Some(SubscriptionVerdict::Dismissed), None, TODAY).unwrap();
    assert_eq!(state(), SubscriptionState::Dismissed);
    vault.mark_subscription(key, Some(SubscriptionVerdict::Confirmed), None, TODAY).unwrap();
    assert_eq!(state(), SubscriptionState::Confirmed);
    assert_eq!(vault.subscription_book().unwrap().marks.len(), 1);

    // An undo puts back the day it was first said.
    let first = Date::constant(2026, 9, 20);
    let cancelled = Some(SubscriptionVerdict::Cancelled);
    vault.mark_subscription(key, cancelled, Some(first), TODAY).unwrap();
    let sub = vault.money_subscriptions(TODAY).unwrap().subscriptions.remove(0);
    assert_eq!(sub.marked_on, Some(first));
    assert_eq!(sub.charged_after_cancel, Some(Date::constant(2026, 10, 3)));
    let later = Some(Date::constant(2026, 11, 6));
    assert!(vault.mark_subscription(key, cancelled, later, TODAY).is_err());

    vault.mark_subscription(key, None, None, TODAY).unwrap();
    assert_eq!(state(), SubscriptionState::Found);
    assert!(vault.subscription_book().unwrap().marks.is_empty());

    assert_eq!(
        vault.mark_subscription("nobody|USD", None, None, TODAY).unwrap_err().code(),
        "invalid"
    );
}

#[test]
fn the_first_look_says_nothing_and_later_news_is_told_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let account = account(&vault);

    // Nothing to look at yet, so nothing is primed.
    assert!(vault.take_subscription_news(TODAY).unwrap().is_empty());
    assert!(!vault.subscription_book().unwrap().primed);

    charges(&vault, &account, "Netflix", 6..=10, -1549);
    assert!(vault.take_subscription_news(TODAY).unwrap().is_empty());
    assert!(vault.subscription_book().unwrap().primed);

    charges(&vault, &account, "Netflix", 11..=11, -1799);
    charges(&vault, &account, "Spotify", 10..=11, -1099);
    let news = vault.take_subscription_news(TODAY).unwrap();
    let what: Vec<SubscriptionNewsKind> = news.iter().map(|n| n.what).collect();
    assert_eq!(what, [SubscriptionNewsKind::PriceUp, SubscriptionNewsKind::New]);
    assert!(vault.take_subscription_news(TODAY).unwrap().is_empty());
}

#[test]
fn a_hidden_account_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut account = account(&vault);
    charges(&vault, &account, "Box club", 6..=11, -1200);
    assert_eq!(vault.money_subscriptions(TODAY).unwrap().monthly, 1200);

    account.hidden = true;
    vault.save_bank_account(&account).unwrap();
    assert!(vault.money_subscriptions(TODAY).unwrap().subscriptions.is_empty());
    let from = Date::constant(2026, 11, 1);
    assert!(vault.money_merchants(from, TODAY, 5).unwrap().is_empty());
    assert!(vault.money_daily(from, TODAY).unwrap().iter().all(|d| d.spending == 0));
}

#[test]
fn a_read_only_or_locked_vault_marks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let account = account(&vault);
    charges(&vault, &account, "Box club", 6..=11, -1200);

    let second = jatayu_vault::open(dir.path()).unwrap();
    assert!(!second.is_writable(), "the second open should be read-only");
    assert_eq!(second.money_subscriptions(TODAY).unwrap().subscriptions.len(), 1);
    let refused =
        second.mark_subscription("box club|USD", Some(SubscriptionVerdict::Confirmed), None, TODAY);
    assert_eq!(refused.unwrap_err().code(), "vault_in_use");
    assert_eq!(second.take_subscription_news(TODAY).unwrap_err().code(), "vault_in_use");

    vault.lock();
    assert_eq!(vault.money_subscriptions(TODAY).unwrap_err().code(), "locked");
    assert!(vault.take_subscription_news(TODAY).is_err());
}
