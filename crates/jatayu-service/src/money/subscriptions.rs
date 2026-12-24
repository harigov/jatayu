//! Saying what is new about the subscriptions, once.

use crate::ctx::Scope;
use crate::events::{Level, Notification};
use crate::service::{Service, blocking};
use jatayu_core::money::amount::format_minor;
use jatayu_core::money::recurring::Cadence;
use jatayu_core::money::subscriptions::{SubscriptionNews, SubscriptionNewsKind};
use std::sync::Arc;

/// The most said one by one; the rest are counted in one more.
const MOST: usize = 3;

/// Look for a new subscription, a price that went up and a charge after one
/// was cancelled, and raise a notice for each. Called after transactions
/// arrive, by a sync or an import. Never fails the caller: a problem is
/// logged.
pub async fn check(svc: &Arc<Service>) {
    let Some(vault) = svc.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() || !vault.supports_money() {
        return;
    }
    let today = svc.today();
    let svc = svc.clone();
    // Taken and said in one step on the blocking pool: what is noted as told
    // is said even if the caller is stopped meanwhile.
    let said = blocking(move || {
        for notice in notices(&vault.take_subscription_news(today)?) {
            svc.events().notify(notice);
        }
        Ok(())
    })
    .await;
    if let Err(e) = said {
        // The code alone: a message could name a payee.
        tracing::warn!(code = %e.code, "money: could not look for subscription news");
    }
}

fn notices(news: &[SubscriptionNews]) -> Vec<Notification> {
    let mut notices: Vec<Notification> = news.iter().take(MOST).map(notice).collect();
    let rest = news.len().saturating_sub(MOST);
    if rest > 0 {
        let title = if rest == 1 {
            "1 more thing about your subscriptions".to_string()
        } else {
            format!("{rest} more things about your subscriptions")
        };
        notices.push(
            Notification::new(Level::Info, title)
                .body("See them in Money → Subscriptions.")
                .key("money:subscription:more")
                .domain(Scope::Money)
                .for_user(),
        );
    }
    notices
}

fn notice(news: &SubscriptionNews) -> Notification {
    let sub = &news.subscription;
    let money = |amount| super::with_currency(&format_minor(amount, &sub.currency), &sub.currency);
    let amount = money(sub.amount);
    let every = match sub.cadence {
        Cadence::Weekly => "a week",
        Cadence::Biweekly => "every two weeks",
        Cadence::Monthly => "a month",
        Cadence::Quarterly => "every three months",
        Cadence::Yearly => "a year",
    };
    let (title, body) = match news.what {
        SubscriptionNewsKind::New => {
            (format!("New subscription: {}", sub.payee), format!("{amount} {every}."))
        }
        SubscriptionNewsKind::PriceUp => {
            let was = match sub.previous_amount {
                Some(before) => format!(", was {}", money(before)),
                None => String::new(),
            };
            (format!("{} went up", sub.payee), format!("Now {amount} {every}{was}."))
        }
        SubscriptionNewsKind::ChargedAfterCancel => {
            let day = sub.charged_after_cancel.unwrap_or(sub.last);
            (
                format!("{} charged you after you canceled", sub.payee),
                format!("{amount} on {}.", day.strftime("%B %-d, %Y")),
            )
        }
    };
    Notification::new(Level::Info, title)
        .body(body)
        .key(format!("money:subscription:{}", news.id))
        .domain(Scope::Money)
        .for_user()
}
