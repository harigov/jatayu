//! The skills that ship with the core name tools, which are here.

use jatayu_core::agent::skill_library::library;

/// A skill that sends the model to a tool that was renamed or never
/// existed costs a failed step every time it is followed. Anything in
/// backticks written like a tool -- lower case, with an underscore -- has
/// to be one, or be listed here as something else.
#[test]
fn every_tool_a_skill_names_exists() {
    // Declared by the service and in its core, so the catalogue here does
    // not know them.
    const SERVICE_CORE: &[&str] =
        &["web_search", "read_web_page", "get_weather", "load_tools", "read_own_journal"];
    // Arguments and fields of the tools, not tools.
    const FIELDS: &[&str] = &["avoid_loading", "due_only", "filled_from"];
    for s in library() {
        for word in s.instructions.split('`').skip(1).step_by(2) {
            let like_a_tool =
                word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            assert!(
                !like_a_tool
                    || crate::tools::find(word).is_some()
                    || crate::tools::kit_of(word).is_some()
                    || SERVICE_CORE.contains(&word)
                    || FIELDS.contains(&word),
                "skills/{}.md names `{word}`, which is not a tool",
                s.slug
            );
        }
    }
}
