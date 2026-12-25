//! What comes round by itself in Money and Health: a yearly charge about to be taken,
//! a price that has gone up, a medicine that is running out.
//!
//! Said by the app, in its own words. A brief's model is shown nothing of either app,
//! so these never reach it, and what they become is marked as private in the brief
//! ([`BriefPart::private`](jatayu_core::brief::BriefPart::private)), which keeps it
//! from whatever model reads the brief afterwards. A bill that pays itself is not
//! mentioned.

use super::choosing::Before;
use super::list::{Life, day_words};
use jatayu_core::brief::{BriefEntry, BriefKind, DayKind, EntryKind};
use jatayu_core::health::schedule::{days_left, needs_refill};
use jatayu_core::health::{MedStatus, Medication};
use jatayu_core::money::amount::format_minor;
use jatayu_core::money::recurring::Cadence;
use jatayu_core::money::subscriptions::{Subscription, SubscriptionState};
use jiff::civil::Date;

/// The most said in one brief.
const MOST: usize = 2;
/// How long before a yearly charge it is worth deciding about, and how long before
/// another one that costs more than it did.
const YEARLY_DAYS: i32 = 16;
const DEARER_DAYS: i32 = 4;
/// Few enough days of a medicine left to say so every day.
const NEARLY_OUT: f64 = 3.0;

pub(super) fn upkeep(life: &Life, before: &Before) -> Vec<BriefEntry> {
    if !matches!(life.kind, BriefKind::Morning | BriefKind::Weekly) {
        return Vec::new();
    }
    let on = |app: &str| !life.vault.app_off(app);
    let mut out = Vec::new();
    if life.vault.supports_health() && on("health") {
        for m in life.vault.list_medications().unwrap_or_default() {
            let Some((entry, pressing)) = refill(&m) else { continue };
            if pressing || before.rested(&entry.key, life.today) {
                out.push(entry);
            }
        }
    }
    if life.vault.supports_money() && on("money") && life.day(life.ahead).kind != DayKind::Quiet {
        let report = life.vault.money_subscriptions(life.today);
        for s in report.map(|r| r.subscriptions).unwrap_or_default() {
            let entry = renewal(&s, life.today);
            out.extend(entry.filter(|e| before.rested(&e.key, life.today)));
        }
    }
    out.retain(|e| !life.book.is_in_hand(&e.key));
    out.truncate(MOST);
    out
}

/// A medicine down to its reminder, and whether it is all but gone.
fn refill(m: &Medication) -> Option<(BriefEntry, bool)> {
    if m.status != MedStatus::Active || !needs_refill(m) {
        return None;
    }
    let left = days_left(m)?;
    let days = match left.floor() as i64 {
        0 => "less than a day".to_string(),
        1 => "about a day".to_string(),
        n => format!("about {n} days"),
    };
    let title = format!("Refill {}: {days} left", m.name.trim());
    Some((
        BriefEntry::new(EntryKind::Occasion, format!("refill:{}", m.id), title),
        left <= NEARLY_OUT,
    ))
}

/// A charge there is something to decide about.
fn renewal(s: &Subscription, today: Date) -> Option<BriefEntry> {
    if !matches!(s.state, SubscriptionState::Found | SubscriptionState::Confirmed) {
        return None;
    }
    let next = s.next.filter(|day| *day >= today)?;
    let days = (next - today).get_days();
    let dearer = s.previous_amount.filter(|before| {
        *before < s.amount && s.changed_on.is_some_and(|on| (today - on).get_days() <= 45)
    });
    let yearly = s.cadence == Cadence::Yearly && days <= YEARLY_DAYS;
    if !yearly && !(dearer.is_some() && days <= DEARER_DAYS) {
        return None;
    }
    let amount = |minor| format_minor(minor, &s.currency);
    let up = dearer.map(|b| format!(", up from {}", amount(b))).unwrap_or_default();
    let title = format!("{} renews {}, {}{up}", s.payee, day_words(next), amount(s.amount));
    let mut entry =
        BriefEntry::new(EntryKind::Occasion, format!("renewal:{}:{next}", s.key), title);
    entry.by = Some(next);
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::id::{BankAccountId, TxnId};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 11, 17);

    fn subscription(cadence: Cadence, next: Date) -> Subscription {
        Subscription {
            key: "routewise".into(),
            payee: "Routewise".into(),
            account_id: BankAccountId::new(),
            amount: 24_000,
            currency: "USD".into(),
            cadence,
            monthly: 2_000,
            yearly: 24_000,
            count: 3,
            first: date(2024, 12, 1),
            last: date(2025, 12, 1),
            next: Some(next),
            category: None,
            state: SubscriptionState::Found,
            marked_on: None,
            is_new: false,
            previous_amount: None,
            changed_on: None,
            charged_after_cancel: None,
            latest_txn: TxnId::new(),
        }
    }

    #[test]
    fn a_charge_is_said_only_where_there_is_something_to_decide() {
        let yearly = subscription(Cadence::Yearly, date(2026, 12, 1));
        let entry = renewal(&yearly, TODAY).expect("two weeks to decide");
        assert!(entry.title.starts_with("Routewise renews Tuesday"), "{}", entry.title);
        assert!(entry.title.contains("240"), "{}", entry.title);
        assert!(renewal(&subscription(Cadence::Yearly, date(2027, 1, 20)), TODAY).is_none());

        // A monthly one pays itself, and is silent unless it costs more than it did.
        let mut monthly = subscription(Cadence::Monthly, date(2026, 11, 19));
        assert!(renewal(&monthly, TODAY).is_none());
        monthly.previous_amount = Some(20_000);
        monthly.changed_on = Some(date(2026, 10, 19));
        let entry = renewal(&monthly, TODAY).expect("it went up");
        assert!(entry.title.contains("up from"), "{}", entry.title);
        monthly.state = SubscriptionState::Cancelled;
        assert!(renewal(&monthly, TODAY).is_none());
    }

    #[test]
    fn a_medicine_is_said_when_it_is_down_to_its_reminder() {
        let medicine = |remaining: f64| -> Medication {
            serde_json::from_value(serde_json::json!({
                "id": jatayu_core::id::MedicationId::new(),
                "name": "Levothyroxine",
                "supply": { "remaining": remaining, "refillDays": 7 },
                "createdAt": "2026-01-01T00:00:00Z",
                "updatedAt": "2026-01-01T00:00:00Z",
            }))
            .unwrap()
        };
        assert!(refill(&medicine(30.0)).is_none());
        let (entry, pressing) = refill(&medicine(6.0)).unwrap();
        assert_eq!(entry.title, "Refill Levothyroxine: about 6 days left");
        assert!(!pressing);
        assert!(refill(&medicine(2.0)).unwrap().1, "said every day once it is all but gone");
    }
}
