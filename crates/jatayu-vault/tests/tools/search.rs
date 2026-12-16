//! The unified `search` tool across the vault's record kinds.

use super::support::{call, call_err, ctx, vault};
use jatayu_core::agent::tools::{self, Domain, ToolContext};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::json;

fn day(y: i16, m: i8, d: i8) -> Timestamp {
    Date::new(y, m, d).unwrap().to_zoned(TimeZone::UTC).unwrap().timestamp()
}

fn kinds(out: &serde_json::Value) -> Vec<&str> {
    out["results"].as_array().unwrap().iter().map(|hit| hit["kind"].as_str().unwrap()).collect()
}

#[test]
fn one_search_finds_entries_notes_tasks_projects_and_library_items() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let journal = jatayu_core::Journal::new("Daily");
    vault.save_journal(&journal).unwrap();
    call(
        &vault,
        "create_entry",
        json!({
            "journal_id": journal.id.to_string(),
            "date": "2026-09-01",
            "title": "DeepSeek notes",
            "body": "DeepSeek deployment notes",
        }),
    );
    let note_id = call(
        &vault,
        "create_note",
        json!({ "title": "Model", "body": "DeepSeek model notes" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut note = vault.note(note_id.parse().unwrap()).unwrap();
    note.updated_at = day(2026, 9, 2);
    vault.overwrite_note(&note).unwrap();

    call(
        &vault,
        "create_project",
        json!({ "name": "DeepSeek rollout", "notes": "deepseek plan", "due_date": "2026-09-09" }),
    );
    call(&vault, "create_task", json!({ "title": "Email DeepSeek", "due_date": "2026-09-10" }));
    vault.seed_library().unwrap();
    let shelf = call(&vault, "list_shelves", json!({}))[0]["id"].as_str().unwrap().to_string();
    let item = call(
        &vault,
        "create_item",
        json!({ "shelf_id": shelf, "title": "DeepSeek paper", "creator": "DeepSeek" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    call(
        &vault,
        "update_item",
        json!({ "item_id": item, "status": "done", "finished_on": "2026-09-05" }),
    );

    // With no types it searches every kind.
    let all = call(&vault, "search", json!({ "query": "deepseek" }));
    let found = kinds(&all);
    for kind in ["entry", "note", "task", "project", "item"] {
        assert!(found.contains(&kind), "missing {kind}: {all}");
    }
    assert_eq!(all["count"], 5, "{all}");

    // Type filtering narrows to one kind; singular aliases are understood.
    let only_tasks = call(&vault, "search", json!({ "query": "deepseek", "types": ["tasks"] }));
    assert_eq!(kinds(&only_tasks), ["task"], "{only_tasks}");
    let only_project = call(&vault, "search", json!({ "query": "deepseek", "types": ["project"] }));
    assert_eq!(kinds(&only_project), ["project"], "{only_project}");
    let only_notes = call(&vault, "search", json!({ "query": "deepseek", "types": ["notes"] }));
    assert_eq!(kinds(&only_notes), ["note"], "{only_notes}");

    // Every query word must appear, not the phrase as one literal substring.
    let multi = call(&vault, "search", json!({ "query": "deepseek paper", "types": ["library"] }));
    assert_eq!(kinds(&multi), ["item"], "{multi}");
    // Quotes and trailing punctuation are separators for the filtered kinds,
    // as they are for the indexed ones.
    let quoted =
        call(&vault, "search", json!({ "query": "\"DeepSeek rollout\"", "types": ["projects"] }));
    assert_eq!(kinds(&quoted), ["project"], "{quoted}");
    let punctuation = call(&vault, "search", json!({ "query": "DeepSeek.", "types": ["tasks"] }));
    assert_eq!(kinds(&punctuation), ["task"], "{punctuation}");

    // Legacy scope/journal filtering still works on the same tool.
    let scoped = call(&vault, "search", json!({ "query": "deepseek", "scope": "notes" }));
    assert_eq!(kinds(&scoped), ["note"], "{scoped}");
    let journal_narrowed = call(
        &vault,
        "search",
        json!({ "query": "deepseek", "journal_id": journal.id.to_string() }),
    );
    assert_eq!(kinds(&journal_narrowed), ["entry"], "{journal_narrowed}");
}

#[test]
fn dates_filter_each_kind_by_its_own_date() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let journal = jatayu_core::Journal::new("Daily");
    vault.save_journal(&journal).unwrap();
    call(
        &vault,
        "create_entry",
        json!({
            "journal_id": journal.id.to_string(),
            "date": "2026-09-01",
            "title": "DeepSeek notes",
            "body": "DeepSeek notes",
        }),
    );
    let note_id = call(
        &vault,
        "create_note",
        json!({ "title": "DeepSeek note", "body": "DeepSeek model notes" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut note = vault.note(note_id.parse().unwrap()).unwrap();
    note.updated_at = day(2026, 9, 2);
    vault.overwrite_note(&note).unwrap();

    call(&vault, "create_project", json!({ "name": "DeepSeek rollout", "due_date": "2026-09-09" }));
    call(&vault, "create_task", json!({ "title": "Email DeepSeek", "due_date": "2026-09-10" }));
    vault.seed_library().unwrap();
    let shelf = call(&vault, "list_shelves", json!({}))[0]["id"].as_str().unwrap().to_string();
    let item = call(&vault, "create_item", json!({ "shelf_id": shelf, "title": "DeepSeek paper" }))
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    call(
        &vault,
        "update_item",
        json!({ "item_id": item, "status": "done", "finished_on": "2026-09-05" }),
    );

    // Task due 9/10 and project due 9/9 are inside; the 9/1 entry, 9/2 note
    // and 9/5 finished item are outside.
    let sep_9_10 = call(
        &vault,
        "search",
        json!({ "query": "deepseek", "from": "2026-09-09", "to": "2026-09-10" }),
    );
    let mut found = kinds(&sep_9_10);
    found.sort_unstable();
    assert_eq!(found, ["project", "task"], "{sep_9_10}");

    // Notes filter by the day they were last changed.
    let note_day = call(
        &vault,
        "search",
        json!({ "query": "deepseek", "types": ["notes"], "from": "2026-09-02", "to": "2026-09-02" }),
    );
    assert_eq!(kinds(&note_day), ["note"], "{note_day}");

    // Library items filter by their finished date.
    let library_day = call(
        &vault,
        "search",
        json!({
            "query": "deepseek",
            "types": ["library"],
            "from": "2026-09-05",
            "to": "2026-09-05",
        }),
    );
    assert_eq!(kinds(&library_day), ["item"], "{library_day}");

    // An undated item is outside an active range.
    let undated_task = call(&vault, "create_task", json!({ "title": "DeepSeek undated" }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!undated_task.is_empty());
    let tasks = call(
        &vault,
        "search",
        json!({
            "query": "undated",
            "types": ["tasks"],
            "from": "2026-09-09",
            "to": "2026-09-10",
        }),
    );
    assert_eq!(tasks["count"], 0, "{tasks}");
}

#[test]
fn bad_search_arguments_are_refused_with_the_alternatives() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let backwards = call_err(
        &vault,
        "search",
        json!({ "query": "x", "from": "2026-09-10", "to": "2026-09-09" }),
    );
    assert!(backwards.contains("`to` is before `from`"), "{backwards}");

    let unknown = call_err(&vault, "search", json!({ "query": "x", "types": ["widgets"] }));
    assert!(unknown.contains("entries") && unknown.contains("tasks"), "{unknown}");
}

#[test]
fn a_caller_kept_from_notes_or_another_kind_does_not_reach_it_through_search() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let journal = jatayu_core::Journal::new("Daily");
    vault.save_journal(&journal).unwrap();
    call(
        &vault,
        "create_entry",
        json!({ "journal_id": journal.id.to_string(), "title": "DeepSeek entry", "body": "DeepSeek" }),
    );
    call(&vault, "create_note", json!({ "title": "DeepSeek note", "body": "DeepSeek" }));

    let withheld = ToolContext { withheld: &[Domain::Notes, Domain::Tasks], ..ctx(&vault) };
    let found = tools::dispatch(&withheld, "search", &json!({ "query": "deepseek" })).unwrap();
    let found_kinds = kinds(&found);
    assert_eq!(found_kinds, ["entry"], "{found}");
}

#[test]
fn a_limit_is_shared_across_kinds_rather_than_filled_by_the_first_one() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let journal = jatayu_core::Journal::new("Daily");
    vault.save_journal(&journal).unwrap();
    for title in ["Crowding one", "Crowding two"] {
        call(
            &vault,
            "create_entry",
            json!({ "journal_id": journal.id.to_string(), "title": title, "body": "crowding" }),
        );
    }
    call(&vault, "create_task", json!({ "title": "Crowding task" }));

    let out = call(&vault, "search", json!({ "query": "crowding", "limit": 2 }));
    assert_eq!(out["count"], 2, "{out}");
    let found = kinds(&out);
    assert!(found.contains(&"entry") && found.contains(&"task"), "{out}");
}
