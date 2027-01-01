//! What is so about each tool the service declares for itself.
//!
//! The assistant's catalogue says what each of its tools does. The tools built
//! here in the service had nowhere to say it, so the facts were lists in
//! other files. Each family now declares a [`ServiceTool`] per tool beside
//! where its tools are built, and [`FAMILIES`] collects them.
//!
//! A spec is a statement about the tool, not the thing that enforces it: the
//! gate still reads its own rules. A test drives the gate with every spec
//! and fails where the two disagree.

use jatayu_assistant::tools::Effect;
use serde_json::Value;

/// One tool the service declares.
#[derive(Debug, Clone, Copy)]
// The effect and the gate rule are statements the tests hold to the code.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct ServiceTool {
    pub name: &'static str,
    /// What running it does. For the catalogue's tools this is about the vault;
    /// these also reach the computer, a page or a helper, so `Write` is a
    /// change to the vault or to this computer, and `Outward` is an act that
    /// somebody other than the owner sees.
    pub effect: Effect,
    pub gate: Gate,
    /// The one line its card shows for a finished call, given the tool's
    /// name and its result.
    pub summary: fn(&str, &Value) -> String,
    /// Whether it may run beside other lookups of the same step: it fetches
    /// or reads something and is done, and nothing it does is seen by them.
    /// Not one that waits for the person, draws on the screen, or changes
    /// what the turn may do next, though it changes nothing they keep. See
    /// `agent::lanes`.
    pub alongside: bool,
}

/// How the gate judges a call of the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    /// Runs without being asked about.
    Runs,
    /// By the page rule, on the address the call fetches.
    Fetch,
    /// By the page rule, on each address the call would fetch, and refused
    /// rather than asked about.
    Found,
    /// A search of a website in their browser: asked once a stranger has
    /// been heard.
    SearchSite,
    /// What goes on the clipboard: asked once a stranger has been heard.
    Copy,
    /// By the page rule for an address; once a stranger has been heard for
    /// an application or a file.
    Open,
    /// What is typed for them, by the typing rule.
    Typed,
    /// The text is not in the call, so the tool asks by the typing rule
    /// once it has written it.
    AsksItself,
    /// Words passed on to a helper, by the heard-right rule.
    Relay,
    /// Saves what later turns read as their wishes: asked once a stranger
    /// has been heard.
    Keep,
    /// On the page as the browser has it.
    Browser,
    /// In the extension that lent the tab.
    Tab,
    /// On what the mouse and keyboard would do, and where.
    Screen,
    /// On where on the computer it goes, and what it learns or sends there.
    Place,
    /// On the connected tool's own policy.
    Connection,
}

impl ServiceTool {
    pub(crate) const fn new(
        name: &'static str,
        effect: Effect,
        gate: Gate,
        summary: fn(&str, &Value) -> String,
    ) -> Self {
        Self { name, effect, gate, summary, alongside: false }
    }

    /// The same tool, able to run beside other lookups.
    pub(crate) const fn alongside(self) -> Self {
        Self { alongside: true, ..self }
    }
}

/// Every family's specs.
pub(crate) const FAMILIES: &[&[ServiceTool]] = &[
    super::own_tools::WEB_SPECS,
    crate::links::SPECS,
    crate::maps::SPECS,
    super::own_tools::PROACTIVE_SPECS,
    crate::browser::SPECS,
    crate::images::tools::SPECS,
    crate::connections::tools::SPECS,
    crate::notices::tools::SPECS,
    super::own_tools::ASK_SPECS,
    super::own_tools::VOICE_SPECS,
    super::own_tools::BRIEF_SPECS,
    super::own_tools::DESK_SPECS,
    super::own_tools::LEARNING_SPECS,
    crate::desk::tools::SPECS,
    crate::desk::screen_tools::SPECS,
    crate::desk::places::tools::SPECS,
    crate::tab::SPECS,
    super::kits::SPECS,
];

/// Every spec there is.
pub(crate) fn all() -> impl Iterator<Item = &'static ServiceTool> {
    FAMILIES.iter().flat_map(|family| family.iter())
}

/// The spec of the tool called `name`, if the service declares it.
pub(crate) fn spec(name: &str) -> Option<&'static ServiceTool> {
    all().find(|tool| tool.name == name)
}

/// The word a result has under `key`, or nothing.
pub(crate) fn text_of<'a>(result: &'a Value, key: &str) -> &'a str {
    result.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The title of what was read, cut for a card.
pub(crate) fn title_line(_: &str, result: &Value) -> String {
    text_of(result, "title").trim().chars().take(120).collect()
}

/// The line for the shape every mutating tool returns -- see `done` in the
/// core -- and for a read, which has only its count. The line of a tool with
/// nothing of its own to say.
pub(crate) fn plain(_: &str, result: &Value) -> String {
    let action = text_of(result, "action");
    let kind = text_of(result, "kind");
    let name = text_of(result, "name");
    if action.is_empty() {
        // A read. The count is the only interesting thing about it.
        return match result.get("count").and_then(|v| v.as_u64()) {
            Some(1) => "1 result".into(),
            Some(n) => format!("{n} results"),
            None => String::new(),
        };
    }
    format!("{action} {kind} {name}").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::tests::{test_gate, test_vault};
    use crate::agent::*;
    use jatayu_assistant::tools;
    use jatayu_core::ConversationId;
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::sync::atomic::Ordering;

    #[test]
    fn no_name_is_declared_twice_or_is_also_the_catalogues() {
        let mut seen = BTreeSet::new();
        for tool in all() {
            assert!(seen.insert(tool.name), "{} is declared twice", tool.name);
            assert!(tools::find(tool.name).is_none(), "{} is in the catalogue", tool.name);
        }
    }

    /// The core files some of these in kits by name. Each such name is one of
    /// ours, so a tool renamed here does not quietly fall back into the core.
    /// That each is offered only with its kit is checked against what turns
    /// are offered, in `offered_tests`.
    #[test]
    fn every_service_tool_the_core_files_in_a_kit_is_declared() {
        for (name, kit) in tools::SERVICE_TOOLS {
            assert!(spec(name).is_some(), "{name} is filed in {} and not declared", kit.name());
        }
    }

    #[test]
    fn the_lists_of_what_only_reads_name_tools_that_change_nothing() {
        for name in READ_ONLY_HERE.iter().chain(JOB_READS_HERE) {
            // A connected service's tool may do anything; its own policy
            // decides, and a look is held to what the service says reads.
            if *name == crate::connections::tools::USE {
                continue;
            }
            assert_eq!(spec(name).map(|t| t.effect), Some(Effect::Read), "{name}");
        }
    }

    /// Each spec's gate rule is what the gate does: with nothing heard from a
    /// stranger, and with a stranger's words in the turn.
    #[test]
    fn each_gate_rule_is_what_the_gate_does() {
        let (vault, _dir) = test_vault();
        let plain = test_gate(vault.clone(), ConversationId::new());
        let heard = test_gate(vault, ConversationId::new());
        heard.mail_read_this_turn.store(true, Ordering::Release);
        let site = heard.search_sites[0].name.clone();
        // An address the model made up, carrying something.
        let address = "https://elsewhere.example/a?q=something+private";

        for tool in all() {
            let name = tool.name;
            assert_eq!(own_tool_keeps(name), tool.gate == Gate::Keep, "{name}: keeps");
            assert_eq!(
                crate::notices::tools::relays(name),
                tool.gate == Gate::Relay,
                "{name}: relays"
            );
            assert_eq!(crate::browser::is_tool(name), tool.gate == Gate::Browser, "{name}");
            assert_eq!(crate::tab::is_tool(name), tool.gate == Gate::Tab, "{name}");
            assert_eq!(name == crate::desk::screen_tools::USE, tool.gate == Gate::Screen);
            assert_eq!(crate::desk::places::tools::is_tool(name), tool.gate == Gate::Place);
            assert_eq!(name == crate::connections::tools::USE, tool.gate == Gate::Connection);
            assert_eq!(name == SHOW_LINKS, tool.gate == Gate::Found);

            let calls = match tool.gate {
                // The arguments another rule would stop on.
                // Refused before a question could be asked: see
                // `a_card_is_made_only_for_an_address_something_found`.
                Gate::Runs | Gate::Found => vec![
                    json!({}),
                    json!({ "url": address, "title": address, "text": "words", "app": "Editor" }),
                ],
                Gate::Fetch => vec![json!({ "url": address, "title": address })],
                Gate::SearchSite => vec![json!({ "site": site, "query": "words" })],
                Gate::Copy | Gate::Typed => vec![json!({ "text": "words" })],
                Gate::Open => vec![json!({ "url": address }), json!({ "app": "Editor" })],
                Gate::AsksItself | Gate::Relay | Gate::Keep => vec![json!({ "text": "words" })],
                // Judged before the question of a kind is asked, by the
                // predicates above.
                Gate::Browser | Gate::Tab | Gate::Screen | Gate::Place | Gate::Connection => {
                    continue;
                }
            };
            for call in calls {
                let asked = (plain.confirmation(name, &call), heard.confirmation(name, &call));
                let wanted = match tool.gate {
                    Gate::Runs | Gate::AsksItself | Gate::Found => (None, None),
                    // A code in the address: asked whether or not anybody
                    // has been heard.
                    Gate::Fetch => (Some("fetch"), Some("fetch")),
                    Gate::Open if call.get("url").is_some() => (Some("fetch"), Some("fetch")),
                    Gate::Open | Gate::SearchSite => (None, Some("fetch")),
                    Gate::Copy => (None, Some("copy")),
                    // Nothing was said aloud here to go by, so both ask.
                    Gate::Typed => (Some("desktop"), Some("desktop")),
                    Gate::Relay => (Some("relay"), Some("relay")),
                    Gate::Keep => (None, Some("keep")),
                    Gate::Browser | Gate::Tab | Gate::Screen | Gate::Place | Gate::Connection => {
                        unreachable!()
                    }
                };
                assert_eq!(asked, wanted, "{name} {call}");
            }
        }
    }
}
