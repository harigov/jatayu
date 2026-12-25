//! **The phone's own calendars**: which of them were chosen, and what the
//! vault has of each.
//!
//! An iPhone already has its owner's calendars, so Jatayu asks to read them
//! rather than for an address and a password again. The person ticks the ones
//! they want; each sync reads those and sends one whose events changed
//! (`jatayu_service::phonecal`). The parts that need no phone are here, where
//! a desktop's tests reach them; `calendars_shell` asks the phone and the
//! vault.
//!
//! Only what was chosen is kept in `phone.json`, never an event. Which of
//! them the vault still holds is the vault's to say, and it is asked when
//! somebody looks at the list (`agree`) -- not on every sync, where a read
//! every ten minutes would keep the vault from ever locking itself.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::config::Outcome;

/// A calendar the person chose, as `phone.json` keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Chosen {
    /// What the vault files it under: the phone's id for it when it was
    /// chosen, which it keeps when the phone's own changes.
    pub remote_id: String,
    /// The phone's id for it now.
    pub id: String,
    /// What it was called on the phone, and where the phone had it from: how
    /// it is found again once its id has changed.
    pub name: String,
    pub account: String,
    /// The events the vault last took, as [`digest`] says them; empty when it
    /// has none of them yet.
    pub sent: String,
}

/// `calendars` in `phone.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CalendarsConfig {
    pub chosen: Vec<Chosen>,
    /// What became of the last sync.
    pub last: Outcome,
}

impl CalendarsConfig {
    /// The vault took the events `digest` says, of the calendar it knows as
    /// `remote_id` and the phone, now, as `id`.
    pub(crate) fn sent(&mut self, remote_id: &str, id: &str, digest: String) {
        if let Some(one) = self.chosen.iter_mut().find(|c| c.remote_id == remote_id) {
            one.id = id.to_string();
            one.sent = digest;
        }
    }

    /// The vault holds that calendar no more: somebody unsubscribed from it.
    pub(crate) fn drop(&mut self, remote_id: &str) {
        self.chosen.retain(|c| c.remote_id != remote_id);
    }
}

/// A calendar the phone has now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnPhone {
    pub id: String,
    pub name: String,
    /// `#rrggbb`, or empty.
    pub color: String,
    pub account: String,
    /// `"own"`, `"subscribed"` or `"birthdays"`.
    pub kind: &'static str,
}

/// What `phone_calendars` answers: `PhoneCalendars` in `ui/src/lib/types/phone.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CalendarsStatus {
    /// This phone's calendars can be read at all: an iPhone's.
    pub available: bool,
    /// `"granted"`, `"ask"` or `"denied"`.
    pub access: &'static str,
    /// What the phone has; empty unless access is granted.
    pub calendars: Vec<Offered>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// One of them, and whether it was chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Offered {
    #[serde(flatten)]
    pub calendar: OnPhone,
    pub chosen: bool,
}

impl CalendarsStatus {
    /// A phone whose calendars Jatayu cannot read: an Android one.
    pub(crate) fn unavailable() -> Self {
        Self {
            available: false,
            access: "denied",
            calendars: Vec::new(),
            last_at: None,
            last_error: None,
        }
    }

    pub(crate) fn new(
        access: &'static str,
        on_phone: Vec<OnPhone>,
        config: &CalendarsConfig,
    ) -> Self {
        let taken: HashSet<String> = config
            .chosen
            .iter()
            .filter_map(|c| find(c, &config.chosen, &on_phone))
            .map(|c| c.id.clone())
            .collect();
        Self {
            available: true,
            access,
            calendars: on_phone
                .into_iter()
                .map(|calendar| Offered { chosen: taken.contains(&calendar.id), calendar })
                .collect(),
            last_at: config.last.at,
            last_error: (!config.last.error.is_empty()).then(|| config.last.error.clone()),
        }
    }
}

/// `one` as the phone has it now. By its id; failing that by its name and
/// account, since a full sync of an account can give its calendars new ids --
/// only when one alone answers to them, and not one that was chosen itself.
pub(crate) fn find<'a>(
    one: &Chosen,
    chosen: &[Chosen],
    on_phone: &'a [OnPhone],
) -> Option<&'a OnPhone> {
    if let Some(same) = on_phone.iter().find(|c| c.id == one.id) {
        return Some(same);
    }
    let mut alike = on_phone.iter().filter(|c| {
        c.name == one.name && c.account == one.account && !chosen.iter().any(|o| o.id == c.id)
    });
    let found = alike.next()?;
    alike.next().is_none().then_some(found)
}

/// What is chosen once the person ticked `ids`: those, in the phone's order,
/// each as it was kept if it was chosen already. One chosen before that the
/// phone does not have just now -- signed out of its account for the moment --
/// was not on the list to untick, so it stays.
pub(crate) fn choose(before: &[Chosen], on_phone: &[OnPhone], ids: &[String]) -> Vec<Chosen> {
    let mut kept: Vec<Chosen> = Vec::new();
    for calendar in on_phone.iter().filter(|c| ids.contains(&c.id)) {
        let known = before
            .iter()
            .find(|c| find(c, before, on_phone).is_some_and(|found| found.id == calendar.id));
        kept.push(match known {
            Some(known) => Chosen { id: calendar.id.clone(), ..known.clone() },
            None => Chosen {
                remote_id: calendar.id.clone(),
                id: calendar.id.clone(),
                name: calendar.name.clone(),
                account: calendar.account.clone(),
                sent: String::new(),
            },
        });
    }
    kept.extend(before.iter().filter(|c| find(c, before, on_phone).is_none()).cloned());
    kept
}

/// What is chosen, by the vault's word: `held` is what `list_calendars`
/// answered there, and `device` what the vault calls this phone. One it holds
/// no more was unsubscribed from; one kept nowhere here was chosen on a phone
/// this vault was restored from, and carries on.
pub(crate) fn agree(kept: &[Chosen], held: &Value, device: &str) -> Vec<Chosen> {
    let text = |value: &Value, key: &str| {
        value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
    };
    held.as_array()
        .into_iter()
        .flatten()
        .filter_map(|calendar| {
            let origin = calendar.get("origin")?;
            if text(origin, "type") != "device" || text(origin, "device") != device {
                return None;
            }
            let remote_id = text(origin, "remoteId");
            Some(kept.iter().find(|c| c.remote_id == remote_id).cloned().unwrap_or_else(|| {
                Chosen {
                    id: remote_id.clone(),
                    remote_id,
                    name: text(calendar, "name"),
                    account: text(origin, "account"),
                    sent: String::new(),
                }
            }))
        })
        .collect()
}

/// The moments a calendar is read between, in milliseconds: a year back and
/// two forward, as every other calendar is synced, from the first of the
/// month. By the month so that a calendar nobody touched reads the same
/// tomorrow and is not sent again for having lost a day off its end. Inside
/// the four years an iPhone answers for at once.
pub(crate) fn window(today: Date) -> (i64, i64) {
    let first = today.first_of_month();
    let at = |months: i64| {
        let day = first.checked_add(jiff::Span::new().months(months)).unwrap_or(first);
        jiff::tz::TimeZone::UTC.to_timestamp(day.at(0, 0, 0, 0)).map_or(0, |t| t.as_millisecond())
    };
    (at(-12), at(25))
}

/// A word for `events` that changes when any of them does. Only ever compared
/// with another made by this phone, and one that comes out differently after
/// an update costs a calendar sent once more.
pub(crate) fn digest(events: &[Value]) -> String {
    let mut hasher = DefaultHasher::new();
    events.len().hash(&mut hasher);
    for event in events {
        event.to_string().hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn on_phone(id: &str, name: &str, account: &str) -> OnPhone {
        OnPhone {
            id: id.into(),
            name: name.into(),
            account: account.into(),
            color: "#1badf8".into(),
            kind: "own",
        }
    }

    fn kept(remote_id: &str, id: &str, name: &str, sent: &str) -> Chosen {
        Chosen {
            remote_id: remote_id.into(),
            id: id.into(),
            name: name.into(),
            account: "iCloud".into(),
            sent: sent.into(),
        }
    }

    #[test]
    fn a_calendar_whose_id_changed_is_found_by_its_name_when_only_one_answers_to_it() {
        let chosen = [kept("A", "A", "Home", "x"), kept("B", "B", "Work", "y")];
        let now = [on_phone("A2", "Home", "iCloud"), on_phone("B", "Work", "iCloud")];
        assert_eq!(find(&chosen[0], &chosen, &now).map(|c| c.id.as_str()), Some("A2"));
        assert_eq!(find(&chosen[1], &chosen, &now).map(|c| c.id.as_str()), Some("B"));

        let two = [on_phone("A2", "Home", "iCloud"), on_phone("A3", "Home", "iCloud")];
        assert_eq!(find(&chosen[0], &chosen, &two), None, "which of the two is a guess");
        let elsewhere = [on_phone("A2", "Home", "Gmail")];
        assert_eq!(find(&chosen[0], &chosen, &elsewhere), None);

        // Two of one name, the other chosen by its own id: not this one's.
        let pair = [kept("A", "A", "Home", "x"), kept("A2", "A2", "Home", "z")];
        assert_eq!(find(&pair[0], &pair, &now[..1]), None);
    }

    #[test]
    fn ticking_keeps_what_was_sent_and_what_is_not_on_the_list() {
        let before =
            [kept("A", "A", "Home", "x"), kept("B", "B", "Work", "y"), kept("C", "C", "Gone", "z")];
        let now = [
            on_phone("A2", "Home", "iCloud"),
            on_phone("B", "Work", "iCloud"),
            on_phone("D", "Family", "iCloud"),
        ];
        let after = choose(&before, &now, &["D".into(), "A2".into(), "nobody".into()]);
        assert_eq!(
            after,
            [
                kept("A", "A2", "Home", "x"),
                kept("D", "D", "Family", ""),
                kept("C", "C", "Gone", "z"),
            ],
            "Work was unticked; Gone could not be"
        );
    }

    #[test]
    fn the_vault_says_what_is_still_chosen() {
        let before = [kept("A", "A2", "Home", "x"), kept("B", "B", "Work", "y")];
        let held = json!([
            { "name": "Renamed", "origin": { "type": "device", "device": "me", "remoteId": "A", "account": "iCloud" } },
            { "name": "Old", "origin": { "type": "device", "device": "me", "remoteId": "O", "account": "iCloud" } },
            { "name": "Theirs", "origin": { "type": "device", "device": "you", "remoteId": "T", "account": "iCloud" } },
            { "name": "Feed", "origin": { "type": "url", "url": "https://example.com/a.ics" } },
        ]);
        assert_eq!(
            agree(&before, &held, "me"),
            [kept("A", "A2", "Home", "x"), kept("O", "O", "Old", "")]
        );
        assert!(agree(&before, &Value::Null, "me").is_empty());
    }

    #[test]
    fn what_was_sent_is_kept_by_the_vaults_name_for_it() {
        let mut config =
            CalendarsConfig { chosen: vec![kept("A", "A", "Home", "")], ..Default::default() };
        config.sent("A", "A2", "d1".into());
        config.sent("nobody", "N", "d2".into());
        assert_eq!(config.chosen, [kept("A", "A2", "Home", "d1")]);
        config.drop("A");
        assert!(config.chosen.is_empty());
    }

    #[test]
    fn the_window_moves_by_the_month_and_stays_inside_four_years() {
        let date = |text: &str| text.parse::<Date>().unwrap();
        let (from, to) = window(date("2026-12-24"));
        assert_eq!((from, to), window(date("2026-12-01")));
        assert_ne!((from, to), window(date("2027-01-01")));
        let at = |ms| Timestamp::from_millisecond(ms).unwrap().to_string();
        assert_eq!(
            (at(from), at(to)),
            ("2025-12-01T00:00:00Z".into(), "2029-01-01T00:00:00Z".into())
        );
        assert!(to - from < 4 * 365 * 86_400_000);
    }

    #[test]
    fn the_digest_changes_with_any_event() {
        let one = json!({ "uid": "A", "title": "Lunch" });
        let two = json!({ "uid": "A", "title": "Lunch, moved" });
        assert_eq!(digest(std::slice::from_ref(&one)), digest(std::slice::from_ref(&one)));
        assert_ne!(digest(std::slice::from_ref(&one)), digest(&[two]));
        assert_ne!(digest(&[]), digest(&[one]));
        assert!(!digest(&[]).is_empty(), "an empty calendar sent is not one never sent");
    }

    #[test]
    fn the_status_is_the_shape_the_interface_reads() {
        let config = CalendarsConfig {
            chosen: vec![kept("A", "A", "Home", "x")],
            last: Outcome {
                at: Some("2026-12-24T10:00:00Z".parse().unwrap()),
                error: String::new(),
            },
        };
        let now = vec![on_phone("A", "Home", "iCloud"), on_phone("B", "Work", "iCloud")];
        assert_eq!(
            serde_json::to_value(CalendarsStatus::new("granted", now, &config)).unwrap(),
            json!({
                "available": true,
                "access": "granted",
                "calendars": [
                    { "id": "A", "name": "Home", "color": "#1badf8", "account": "iCloud",
                      "kind": "own", "chosen": true },
                    { "id": "B", "name": "Work", "color": "#1badf8", "account": "iCloud",
                      "kind": "own", "chosen": false },
                ],
                "lastAt": "2026-12-24T10:00:00Z",
            })
        );
        assert_eq!(
            serde_json::to_value(CalendarsStatus::unavailable()).unwrap(),
            json!({ "available": false, "access": "denied", "calendars": [] })
        );
    }
}
