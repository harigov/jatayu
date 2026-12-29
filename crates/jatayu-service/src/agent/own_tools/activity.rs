//! `list_activity`: the record of what happened, read in a chat. See
//! `docs/plans/activity.md`.
//!
//! Beside `list_changes` and on its terms: a chat somebody is having, never a
//! run nobody watches and, not being in the catalogue, never over MCP.

use super::*;
use jatayu_core::activity::{ActivityKind, ActivityQuery};
use jiff::civil::Date;

pub(in crate::agent) const LIST_ACTIVITY: &str = "list_activity";

/// How many rows an answer holds when it is not told, and at most.
const DEFAULT_ROWS: u64 = 30;
const MOST_ROWS: u64 = 100;
/// The most of a row's parts an answer carries.
const PARTS: usize = 10;

pub(in crate::agent) fn list_activity_tool(
    service: Arc<Service>,
    vault: Arc<Vault>,
) -> PortableDynamicTool {
    PortableDynamicTool::new(
        LIST_ACTIVITY,
        "The record of what happened, newest first: what you did in chats, on your own and for \
         mail rules, what other AI tools did, what they were told, when Jatayu was used and on \
         which device, and security events. Use it for \"what did you do today\", \"why did I \
         get that notification\" or \"was my laptop used\". `searchedBackTo` is how far it \
         looked, null when it looked through everything: say so rather than that nothing \
         happened. To undo something, use list_changes.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "kinds": {
                    "type": "array",
                    "items": {
                        "type": "string",
                        "enum": ActivityKind::ALL.map(ActivityKind::as_str),
                    },
                    "description": "Only these: notice (what they were told), work (routines and \
                                    background work), chat, tool (other AI tools), mailRule, use, \
                                    security."
                },
                "app": {
                    "type": "string",
                    "description": "Only one app's, e.g. mail, todo, calendar, notes, health."
                },
                "words": { "type": "string", "description": "Words that must all be in a row." },
                "failed_only": { "type": "boolean", "description": "Only what failed." },
                "since": {
                    "type": "string",
                    "description": "Nothing older than this day, as YYYY-MM-DD."
                },
                "limit": { "type": "integer", "description": "30 when left out, at most 100." }
            },
            "additionalProperties": false
        }),
        move |arguments: Value| {
            let (service, vault) = (service.clone(), vault.clone());
            Box::pin(async move {
                let zone = service.zone_name();
                let answer = crate::service::blocking(move || {
                    Ok(activity_listed(&vault, &arguments, &zone)?)
                })
                .await
                .map_err(|e: CommandError| ToolExecutionError::other(e.message))?;
                Ok(ToolOutput::json(answer))
            })
        },
    )
}

/// What `list_activity` answers. Blocking.
fn activity_listed(vault: &Vault, args: &Value, zone: &str) -> jatayu_core::Result<Value> {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().trim();
    let since = match text("since") {
        "" => None,
        day => Some(
            day.parse::<Date>()
                .ok()
                .and_then(|day| day.in_tz(zone).ok())
                .ok_or_else(|| jatayu_core::Error::Invalid("`since` is YYYY-MM-DD.".into()))?
                .timestamp(),
        ),
    };
    let kinds = args
        .get("kinds")
        .and_then(|v| serde_json::from_value::<Vec<ActivityKind>>(v.clone()).ok())
        .unwrap_or_default();
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(DEFAULT_ROWS);
    let page = vault.activities(&ActivityQuery {
        kinds,
        failed: args.get("failed_only").and_then(Value::as_bool).unwrap_or(false),
        app: Some(text("app").to_string()),
        words: text("words").to_string(),
        limit: limit.clamp(1, MOST_ROWS) as u32,
        ..ActivityQuery::default()
    })?;
    let local = |at: jiff::Timestamp| match at.in_tz(zone) {
        Ok(at) => at.strftime("%Y-%m-%d %H:%M").to_string(),
        Err(_) => at.to_string(),
    };
    let found = page.rows.len();
    let rows: Vec<Value> = page
        .rows
        .into_iter()
        .take_while(|row| since.is_none_or(|since| row.at >= since))
        .map(|row| {
            let parts: Vec<&str> = row
                .parts
                .iter()
                .map(|p| p.text.as_str())
                .filter(|t| !t.is_empty())
                .take(PARTS)
                .collect();
            serde_json::json!({
                "at": local(row.at),
                "what": row.text,
                "by": row.by,
                "device": row.device,
                "detail": row.detail,
                "parts": parts,
                "outcome": row.outcome,
                "told": row.told,
            })
        })
        .collect();
    // Rows left out for their age mean everything since then was seen.
    let back_to = if rows.len() < found { since } else { page.next.map(|c| c.at) };
    Ok(serde_json::json!({
        "count": rows.len(),
        "rows": rows,
        "searchedBackTo": back_to.map(local),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::tests::test_vault;
    use jatayu_core::activity::{Activity, ActivityPart};
    use serde_json::json;

    #[test]
    fn what_happened_is_listed_newest_first_back_to_the_day_asked() {
        let (vault, _dir) = test_vault();
        for (at, text) in [
            ("2026-12-27T10:00:00Z", "Added a task, “Call the bank”"),
            ("2026-12-28T10:00:00Z", "Deleted a note, “Trip to Kyoto”"),
        ] {
            let at: jiff::Timestamp = at.parse().unwrap();
            let mut row = Activity::new(ActivityKind::Chat, at, text);
            row.add(ActivityPart::new(at, text));
            vault.record_activity(row);
        }
        let all = activity_listed(&vault, &json!({}), "UTC").unwrap();
        assert_eq!(all["count"], 2);
        assert_eq!(all["rows"][0]["what"], "Deleted a note, “Trip to Kyoto”");
        assert_eq!(all["searchedBackTo"], Value::Null);

        let today = activity_listed(&vault, &json!({ "since": "2026-12-28" }), "UTC").unwrap();
        assert_eq!(today["count"], 1);
        assert_eq!(today["searchedBackTo"], "2026-12-28 00:00");
    }
}
