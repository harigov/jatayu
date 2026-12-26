//! What was learned, in the prompts of this crate: nothing at all until there
//! is something.

use jatayu_assistant::learned;
use jatayu_assistant::tools::{ToolContext, dispatch};
use jatayu_core::agent::skill_library;
use jatayu_core::learning::Learnable;
use jatayu_core::{Vault, VaultConfig};
use jatayu_vault::create;
use serde_json::json;

fn vault_for_test() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = VaultConfig {
        password: Some("correct horse battery".into()),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    let vault = create(dir.path(), cfg).unwrap();
    (dir, vault)
}

fn own_line(vault: &Vault, prompt: Learnable, text: &str) {
    vault.change_learned(prompt, |l| l.add_own(text, jiff::Timestamp::now()).map(|_| ())).unwrap();
}

fn planning_skill(vault: &Vault) -> String {
    let ctx = ToolContext::new(vault, jiff::civil::date(2026, 12, 21), "UTC");
    let name = &skill_library::find("planning").unwrap().name;
    let read = dispatch(&ctx, "read_skill", &json!({ "name": name })).unwrap();
    read["instructions"].as_str().unwrap().to_string()
}

#[test]
fn with_nothing_learned_there_is_nothing_to_add() {
    let (_dir, vault) = vault_for_test();
    assert_eq!(learned::sections(&vault, &Learnable::ALL), None);
    assert_eq!(planning_skill(&vault), skill_library::find("planning").unwrap().instructions);
}

#[test]
fn each_section_is_named_only_when_there_is_more_than_one() {
    let (_dir, vault) = vault_for_test();
    let both = [Learnable::DayPlan, Learnable::Suggestions];
    own_line(&vault, Learnable::DayPlan, "Keep mornings for writing.");
    let one = learned::sections(&vault, &both).unwrap();
    assert_eq!(one.matches("Keep mornings for writing.").count(), 1, "{one}");
    assert!(!one.contains(Learnable::DayPlan.spec().name), "{one}");

    own_line(&vault, Learnable::Suggestions, "No reading tasks.");
    let two = learned::sections(&vault, &both).unwrap();
    for prompt in both {
        assert!(two.contains(&format!("# {}\n\n", prompt.spec().name)), "{two}");
    }
}

#[test]
fn the_planning_skill_is_handed_over_with_what_was_learned_about_a_week() {
    let (_dir, vault) = vault_for_test();
    own_line(&vault, Learnable::WeekPlan, "Three outcomes at most.");
    own_line(&vault, Learnable::DayPlan, "Keep mornings for writing.");
    let read = planning_skill(&vault);
    assert!(read.starts_with(&skill_library::find("planning").unwrap().instructions));
    assert_eq!(read.matches("Three outcomes at most.").count(), 1, "{read}");
    assert!(!read.contains("Keep mornings"), "the day\u{2019}s own stays with the day");
}
