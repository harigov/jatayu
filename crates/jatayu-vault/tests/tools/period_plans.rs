//! Plans for a week, a month, a quarter or a year, through the tools a model
//! actually has: the planning tools, what the ordinary journal tools say of
//! the Plans journal, and the planning skill that ships with the app.

use super::support::{call, call_err, ctx, ctx_drafting, vault};
use jatayu_core::Vault;
use jatayu_core::agent::skill_library;
use jatayu_core::agent::tools::{self, Drafting, Effect, ToolContext};
use serde_json::{Value, json};

/// A week's plan for the week of Sep 7, 2026, which holds the tests' today.
fn draft(vault: &Vault, body: &str) -> Value {
    call(
        vault,
        "write_period_plan",
        json!({ "period": "week", "date": "2026-09-10", "body": body }),
    )
}

fn unasked(vault: &Vault) -> ToolContext<'_> {
    ctx_drafting(vault, Drafting::default())
}

fn run(ctx: &ToolContext<'_>, tool: &str, args: Value) -> Value {
    tools::dispatch(ctx, tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"))
}

#[test]
fn a_plan_is_made_with_a_link_and_a_version_and_a_stale_one_is_told_to_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let made = draft(&vault, "Sleep before midnight.");
    assert_eq!(made["action"], "created");
    assert_eq!(made["status"], "draft");
    assert_eq!(made["from"], "2026-09-07");
    assert_eq!(made["to"], "2026-09-13");
    assert_eq!(made["title"], "Week of Sep 7, 2026");
    assert_eq!(made["link"], format!("entry:{}", made["id"].as_str().unwrap()));

    let rewrite = |version: &Value| {
        json!({
            "period": "week",
            "date": "2026-09-07",
            "body": "Sleep early.",
            "version": version,
        })
    };
    let second = call(&vault, "write_period_plan", rewrite(&made["version"]));
    assert_eq!(second["action"], "updated");
    assert_eq!(second["id"], made["id"]);
    let err = call_err(&vault, "write_period_plan", rewrite(&made["version"]));
    assert!(err.contains("Read it again"), "{err}");

    let read = call(&vault, "read_period_plans", json!({}));
    assert_eq!(read["count"], 1, "{read}");
    assert_eq!(read["plans"][0]["body"], "Sleep early.");
    assert_eq!(read["plans"][0]["version"], second["version"]);

    // Nobody said yes to a page that has changed since it was read.
    let agree = |version: &Value| json!({ "plan_id": made["id"], "version": version });
    let err = call_err(&vault, "agree_period_plan", agree(&made["version"]));
    assert!(err.contains("Read it again"), "{err}");
    let agreed = call(&vault, "agree_period_plan", agree(&second["version"]));
    assert_eq!(agreed["status"], "agreed");

    // And its title is part of what they agreed to.
    let rename = json!({ "entry_id": made["id"], "title": "Something else" });
    let err = call_err(&vault, "update_entry", rename);
    assert!(err.contains("write_period_plan"), "{err}");
}

#[test]
fn nobody_writes_agrees_or_looks_back_on_a_plan_while_working_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let made = draft(&vault, "Rest.");
    let calls = [
        ("write_period_plan", json!({ "period": "month", "date": "2026-09-07", "body": "x" })),
        ("agree_period_plan", json!({ "plan_id": made["id"], "version": made["version"] })),
        (
            "review_period_plan",
            json!({ "plan_id": made["id"], "version": made["version"], "review": "x" }),
        ),
    ];
    let routine = ToolContext { unattended: true, ..ctx(&vault) };
    for (tool, args) in calls {
        let err = tools::dispatch(&routine, tool, &args).unwrap_err().to_string();
        assert!(err.contains("in a conversation"), "{tool}: {err}");
        assert!(tools::dispatch(&unasked(&vault), tool, &args).is_err(), "{tool}");
    }
    assert_eq!(vault.period_plans(None, None, None).unwrap().len(), 1);
    let read = call(&vault, "read_period_plans", json!({}));
    assert_eq!(read["plans"][0]["status"], "draft");
}

#[test]
fn a_drafts_words_are_kept_from_a_run_working_unasked_until_it_is_agreed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let made = call(
        &vault,
        "write_period_plan",
        json!({
            "period": "week",
            "date": "2026-09-10",
            "title": "Airship week",
            "body": "Buy the zeppelin.",
        }),
    );
    let id = made["id"].clone();
    let dream = unasked(&vault);
    let routine = ToolContext { unattended: true, ..ctx(&vault) };
    for context in [&dream, &routine] {
        kept_from(context, &id);
    }

    call(&vault, "agree_period_plan", json!({ "plan_id": id, "version": made["version"] }));
    for context in [&dream, &routine] {
        let read = run(context, "read_period_plans", json!({}));
        assert_eq!(read["plans"][0]["body"], "Buy the zeppelin.");
        let got = run(context, "get_entry", json!({ "entry_id": id }));
        assert_eq!(got["body"], "Buy the zeppelin.");
        assert_eq!(run(context, "search", json!({ "query": "zeppelin" }))["count"], 1);
    }
}

/// The draft `id` is named to `context`, and none of its words are.
fn kept_from(context: &ToolContext<'_>, id: &Value) {
    let read = run(context, "read_period_plans", json!({}));
    assert_eq!(read["count"], 1, "told it is there: {read}");
    assert!(read["plans"][0].get("body").is_none(), "{read}");
    assert!(read["plans"][0]["withheld"].as_str().unwrap().contains("draft"), "{read}");
    let got = run(context, "get_entry", json!({ "entry_id": id }));
    let listed = run(context, "list_entries", json!({ "journal_id": got["journal_id"] }));
    for said in [&read, &got, &listed] {
        assert!(!said.to_string().contains("Airship"), "its title is one of its words: {said}");
    }
    assert!(got.get("body").is_none(), "{got}");
    assert!(got["withheld"].as_str().unwrap().contains("draft"), "{got}");
    let found = run(context, "search", json!({ "query": "zeppelin" }));
    assert_eq!(found["count"], 0, "{found}");
    assert!(!read.to_string().contains("zeppelin") && !got.to_string().contains("zeppelin"));
}

#[test]
fn the_journal_tools_know_a_plan_is_not_their_diary() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let made = draft(&vault, "Buy the zeppelin.");
    let id = made["id"].clone();
    let plans = vault.plans_journal().unwrap().unwrap().id.to_string();

    // Listed in every run, whatever the learning switches say, and said to be
    // the plans.
    for context in [ctx(&vault), unasked(&vault)] {
        let listed = run(&context, "list_journals", json!({}));
        let row = listed.as_array().unwrap().iter().find(|j| j["id"] == plans.as_str()).unwrap();
        assert!(row["plans"].as_str().unwrap().contains("write_period_plan"), "{row}");

        let all = run(&context, "list_entries", json!({}));
        assert_eq!(all["count"], 0, "{all}");
        let named = run(&context, "list_entries", json!({ "journal_id": plans }));
        assert_eq!(named["entries"][0]["origin"], "assistant", "{named}");
        assert_eq!(named["entries"][0]["plan"]["status"], "draft", "{named}");
        assert_eq!(named["entries"][0]["link"], made["link"]);
    }

    let got = call(&vault, "get_entry", json!({ "entry_id": id }));
    assert_eq!(got["origin"], "assistant");
    assert_eq!(got["plan"]["period"], "week");
    assert_eq!(got["plan"]["from"], "2026-09-07");
    let found = call(&vault, "search", json!({ "query": "zeppelin" }));
    let hit = &found["results"][0];
    assert!(hit["plan"] == true && hit.get("yours").is_none(), "{found}");
    assert_eq!(hit["origin"], "assistant");

    let err = call_err(&vault, "create_entry", json!({ "journal_id": plans, "body": "x" }));
    assert!(err.contains("write_period_plan"), "{err}");

    let rewrite = json!({ "entry_id": id, "body": "Something else." });
    assert_eq!(
        tools::effect_for(&ctx(&vault), "update_entry", &rewrite),
        Some(Effect::Write),
        "refused outright, so there is nothing to confirm"
    );
    let err = call_err(&vault, "update_entry", rewrite);
    assert!(err.contains("write_period_plan"), "{err}");
    let err = call_err(&vault, "update_entry", json!({ "entry_id": id, "date": "2026-09-09" }));
    assert!(err.contains("first day"), "{err}");
    call(
        &vault,
        "update_entry",
        json!({ "entry_id": id, "title": "A quiet week", "tags": ["rest"], "starred": true }),
    );
    let got = call(&vault, "get_entry", json!({ "entry_id": id }));
    assert_eq!(got["title"], "A quiet week");
    assert_eq!(got["body"], "Buy the zeppelin.");
    assert_eq!(got["plan"]["status"], "draft");
}

#[test]
fn the_planning_skill_is_there_with_none_added_and_gone_when_theirs_is_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shipped = skill_library::find("planning").unwrap();

    let read = call(&vault, "read_skill", json!({ "name": shipped.name }));
    assert_eq!(read["instructions"], shipped.instructions.as_str());
    let listed = call(&vault, "list_skills", json!({}));
    assert_eq!(listed["count"], 1, "{listed}");
    let row = &listed["skills"][0];
    assert_eq!(row["standard"], true);
    assert!(row.get("id").is_none() && row.get("updated").is_none(), "{row}");

    // One of the assistant's own making does not take its place.
    let err = call_err(
        &vault,
        "create_skill",
        json!({ "name": "planning", "description": "Plan.", "instructions": "Plan it." }),
    );
    assert!(err.contains("ships with the app"), "{err}");

    let mut copy = shipped.to_skill();
    copy.enabled = false;
    vault.save_skill(&copy).unwrap();
    let err = call_err(&vault, "read_skill", json!({ "name": shipped.name }));
    assert!(err.contains("no skill called"), "{err}");
    let listed = call(&vault, "list_skills", json!({}));
    assert_eq!(listed["count"], 1, "theirs only: {listed}");
    assert_eq!(listed["skills"][0]["enabled"], false);
    assert!(listed["skills"][0].get("standard").is_none(), "{listed}");
}
