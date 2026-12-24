use super::*;

/// One line about what a tool did, for the card in the panel.
///
/// Reads the shape every mutating tool returns -- see `done` in `jatayu_assistant::tools` --
/// and falls back to saying nothing rather than dumping JSON at somebody.
/// The tools the service declares each have a shape of their own, and a line
/// of their own in their [`service_tools::ServiceTool`]: how far through a
/// plan is, which page was read, where the weather is for.
pub(super) fn summarise(tool: &str, output: &ToolOutput) -> String {
    let Some(result) = output.as_json() else {
        return output.as_text().unwrap_or_default().chars().take(120).collect();
    };
    let str_of = |key: &str| result.get(key).and_then(|v| v.as_str()).unwrap_or_default();
    // The tools the service declares each say their own line -- see
    // [`service_tools`].
    if let Some(spec) = service_tools::spec(tool) {
        return (spec.summary)(tool, result);
    }
    match tool {
        // The tool's own answer for these says `started research <question>`
        // through the fallback below, which reads like a log line. The
        // question is the useful part, and `name` already carries it cut to a
        // length a card can hold.
        START_RESEARCH => {
            let what = str_of("name");
            return match str_of("action") {
                "already_started" => format!("already looking into: {what}"),
                _ => format!("looking into: {what}"),
            };
        }
        // The same reading for the two that came after it: `name` is what is
        // watched, or the goal, cut for a card, and `action` says whether a
        // live one for the same thing was found instead of a second made.
        START_WATCH => {
            let what = str_of("name");
            return match str_of("action") {
                "already_started" => format!("already watching: {what}"),
                _ => format!("watching: {what}"),
            };
        }
        START_PROJECT => {
            let what = str_of("name");
            return match str_of("action") {
                "already_started" => format!("already working on: {what}"),
                _ => format!("working on: {what}"),
            };
        }
        // What it changed is for the model, in the tool's own words; the card
        // says which job.
        UPDATE_JOB => {
            let what = str_of("name");
            return if what.is_empty() {
                "updated".to_string()
            } else {
                format!("updated: {what}")
            };
        }
        // What a project told them, as it reads in their conversation.
        REPORT_PROGRESS => {
            let said = str_of("text").trim();
            return if said.is_empty() {
                "told them".to_string()
            } else {
                format!("told them: {}", said.chars().take(100).collect::<String>())
            };
        }
        // A follow job is called "Following Paseo"; stopping it reads as
        // stopping following, not as cancelling a thing called that.
        CANCEL_JOB if str_of("kind") == "follow" => {
            let name = str_of("name").trim();
            let mut chars = name.chars();
            return match chars.next() {
                Some(first) => format!("stopped {}{}", first.to_lowercase(), chars.as_str()),
                None => "stopped following".to_string(),
            };
        }
        CANCEL_JOB => return format!("cancelled: {}", str_of("name")),
        // A file read or described is named; the reply's own words are what
        // it said, and not what a card should repeat.
        READ_FILE => {
            let truncated = result.get("truncated").and_then(Value::as_bool).unwrap_or(false);
            return if truncated {
                format!("{} (the first part)", str_of("name"))
            } else {
                str_of("name").to_string()
            };
        }
        FILE_INFO => return str_of("name").to_string(),
        DOCUMENT_OUTLINE => return str_of("name").to_string(),
        // A document opened to change it, named; and one made or changed,
        // said as it reads rather than "made file report.docx".
        "read_for_editing" => return str_of("name").to_string(),
        "make_document" | "make_presentation" | "make_spreadsheet" | "edit_document"
        | "edit_spreadsheet" => {
            let name = str_of("name");
            return match (str_of("action"), result.get("made_here")) {
                ("made", _) => format!("made {name}"),
                ("unchanged", _) => format!("{name} already says this"),
                (_, Some(Value::Bool(false))) => {
                    format!("rewrote {name}; the earlier version is in Recently deleted")
                }
                _ => format!("changed {name}"),
            };
        }
        READ_DOCUMENT | READ_ATTACHMENT => {
            let page = |key: &str| result.get(key).and_then(Value::as_u64).unwrap_or(0);
            let (from, to) = (page("fromPage"), page("toPage"));
            return match (from, to) {
                (0, _) => str_of("name").to_string(),
                (from, to) if from == to => format!("{}, page {from}", str_of("name")),
                (from, to) => format!("{}, pages {from}\u{2013}{to}", str_of("name")),
            };
        }
        SEARCH_DOCUMENT | SEARCH_DOCUMENTS => {
            let found = result.get("hits").and_then(Value::as_array).map_or(0, Vec::len);
            let what = if found == 1 { "1 place" } else { "places" };
            let what = if found == 1 { what.to_string() } else { format!("{found} {what}") };
            return match str_of("name") {
                "" => format!("{what} for {:?}", str_of("query")),
                name => format!("{what} in {name} for {:?}", str_of("query")),
            };
        }
        // What was done, in the tool's own words, rather than "organized
        // file 3 files".
        ORGANIZE_FILES => {
            let changes: Vec<&str> = result
                .get("changes")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            return changes.join("; ").chars().take(120).collect();
        }
        TRASH_FILES => return format!("trashed {}", str_of("name")),
        JOB_STATUS => {
            // One job: where it stands, and what it is doing if it says. A
            // watch between looks is `waiting` on the wire, which on a card
            // reads as though it were stuck; it is watching.
            if let Some(status) = result.get("status").and_then(Value::as_str) {
                // A follow job between looks is following, and its title
                // already says so: "Following Paseo".
                if str_of("kind") == "follow" && matches!(status, "waiting" | "running") {
                    return str_of("title").trim().to_string();
                }
                let status = if status == "waiting" { "watching" } else { status };
                let progress = str_of("progress").trim();
                return if progress.is_empty() {
                    format!("{status}: {}", str_of("title"))
                } else {
                    format!("{status}: {progress}")
                };
            }
            // Or the recent ones, counted.
            return match result.get("count").and_then(Value::as_u64) {
                Some(1) => "1 in the background".into(),
                Some(n) => format!("{n} in the background"),
                None => String::new(),
            };
        }
        _ => {}
    }
    service_tools::plain(tool, result)
}
