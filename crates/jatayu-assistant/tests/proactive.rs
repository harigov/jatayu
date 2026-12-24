//! What the assistant keeps, over a real SQLite backend: the book, the picture
//! note, the assistant's journal, and tasks being put off.
//!
//! These are the tests of `jatayu-vault/tests/proactive.rs` that need the assistant.

mod support;

use jatayu_core::store::EntryQuery;
use jiff::civil::date;
use support::{call, vault};

#[test]
fn the_assistants_journal_gets_one_page_a_day_appended_to() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let day = date(2026, 11, 27);
    vault.append_assistant_journal("The assistant's journal", day, "## 09:00\n\nWoke up.").unwrap();
    vault.append_assistant_journal("Other name", day, "## 10:00\n\nLet them be.").unwrap();

    let journal = vault.assistant_journal().unwrap().unwrap();
    assert_eq!(journal.name, "The assistant's journal", "made once, the first time");
    let pages = vault
        .entries(&EntryQuery {
            from: Some(day),
            to: Some(day),
            ..EntryQuery::in_journal(journal.id)
        })
        .unwrap();
    assert_eq!(pages.len(), 1);
    let md = vault.entry(pages[0].id).unwrap().body.to_markdown();
    assert!(md.contains("Woke up.") && md.contains("Let them be."), "{md}");
    assert!(md.find("Woke up.").unwrap() < md.find("Let them be.").unwrap());

    // The tool is the same code: it adds to the same page.
    let out = call(
        &vault,
        "write_own_journal",
        serde_json::json!({
            "text": "By the tool", "date": "2026-11-27"
        }),
    );
    assert_eq!(out["action"], "added to");
    let md = vault.entry(pages[0].id).unwrap().body.to_markdown();
    assert!(md.contains("By the tool"), "{md}");
}
