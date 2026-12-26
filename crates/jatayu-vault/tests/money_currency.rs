//! The currency Money counts in, kept in the vault once there are budgets, and
//! the currencies it does not keep.

mod support;
use support::vault;

use jatayu_core::Vault;
use jatayu_core::money::{
    AccessToken, AccountKind, BankLink, CategoryKind, LinkProvider, MoneyCategory,
    PlaidEnvironment, SyncDelta, SyncedAccount,
};
use jiff::civil::Date;

const MONTH: Date = Date::constant(2026, 11, 1);

fn account(vault: &Vault, currency: &str) {
    vault.create_manual_account(currency, AccountKind::Cash, currency).unwrap();
}

fn budget(vault: &Vault) {
    let mut food = MoneyCategory::new("Eating out", "", CategoryKind::Expense);
    food.budget = Some(50_000);
    vault.save_money_category(&food).unwrap();
}

#[test]
fn the_first_budget_keeps_the_currency_it_was_set_in() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    account(&vault, "USD");
    assert_eq!(vault.kept_currency().unwrap(), None, "no budgets, nothing kept");
    budget(&vault);
    assert_eq!(vault.kept_currency().unwrap().as_deref(), Some("USD"));

    // A tie would go to EUR, which sorts first.
    account(&vault, "EUR");
    assert_eq!(vault.money_month(MONTH).unwrap().currency, "USD");

    vault.set_money_currency("eur").unwrap();
    assert_eq!(vault.money_month(MONTH).unwrap().currency, "EUR");
}

#[test]
fn a_budget_set_before_any_account_is_kept_at_the_next_month_read() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    budget(&vault);
    assert_eq!(vault.kept_currency().unwrap(), None, "nothing to work it out from");
    account(&vault, "JPY");
    assert_eq!(vault.money_month(MONTH).unwrap().currency, "JPY");
    assert_eq!(vault.kept_currency().unwrap().as_deref(), Some("JPY"));
}

#[test]
fn crypto_is_refused_for_an_account_kept_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let refused = vault.create_manual_account("Coins", AccountKind::Cash, "btc").unwrap_err();
    assert_eq!(refused.code(), "invalid");

    let mut wallet = vault.create_manual_account("Wallet", AccountKind::Cash, "USD").unwrap();
    wallet.currency = "ETH".into();
    assert!(vault.save_bank_account(&wallet).is_err());
    assert!(vault.set_money_currency("XBT").is_err());
}

#[test]
fn a_synced_crypto_account_is_left_out_and_the_rest_come_in() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let link = BankLink::new(
        LinkProvider::Plaid {
            item_id: "item".into(),
            institution_id: String::new(),
            environment: PlaidEnvironment::Sandbox,
        },
        "Bank",
    );
    vault.add_bank_link(&link, &AccessToken("x".into())).unwrap();
    let synced = |id: &str, currency: &str| SyncedAccount {
        provider_account_id: id.into(),
        name: id.into(),
        official_name: String::new(),
        mask: String::new(),
        kind: AccountKind::Cash,
        subtype: String::new(),
        currency: currency.into(),
        balance: Some(1),
        available: None,
        limit: None,
    };
    let delta = SyncDelta {
        accounts: vec![synced("checking", "USD"), synced("coins", "BTC")],
        upserts: Vec::new(),
        removed: Vec::new(),
    };
    let outcome = vault.apply_bank_sync(link.id, &delta).unwrap();
    assert_eq!((outcome.new_accounts, outcome.crypto_accounts), (1, 1));
    let kept: Vec<String> =
        vault.bank_accounts().unwrap().into_iter().map(|a| a.currency).collect();
    assert_eq!(kept, ["USD"]);
}
