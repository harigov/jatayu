//! What a call that wrote, deleted or sent says in the record of what
//! happened: a past-tense sentence with the thing's own name. See
//! `docs/plans/activity.md`.
//!
//! One row a tool; [`special`] is for what a row cannot say. A name comes from
//! the result, then the arguments, and is never an id, a message's body or
//! anything else the tool was handed to write.

use jatayu_core::activity::{ActivityRecord, clip};
use jatayu_core::hidden::strip_hidden;
use jiff::civil::{Date, Time};
use serde_json::Value;

use super::{Effect, find};

/// The longest a thing's name is in a sentence.
const NAME_CHARS: usize = 80;

/// One call, as the record says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    pub text: String,
    /// The app, as the interface names its sections; empty for none.
    pub app: &'static str,
    /// What Open would open. None for what is gone.
    pub record: Option<ActivityRecord>,
    /// It sent or deleted something.
    pub weighty: bool,
}

struct Say {
    tool: &'static str,
    says: &'static str,
    app: &'static str,
    /// The record's kind as change events spell it; empty for no record.
    kind: &'static str,
    /// The argument holding its id, when the result has none.
    id: &'static str,
    /// Where its name is, looked up in the result and then the arguments.
    name: &'static [&'static str],
}

const fn say(
    tool: &'static str,
    says: &'static str,
    app: &'static str,
    kind: &'static str,
    id: &'static str,
    name: &'static [&'static str],
) -> Say {
    Say { tool, says, app, kind, id, name }
}

const NAME: &[&str] = &["name"];
const TITLE: &[&str] = &["name", "title"];
const NONE: &[&str] = &[];

#[rustfmt::skip]
const SAYS: &[Say] = &[
    // Home, custom cards and sessions.
    say("arrange_board", "Arranged the cards on a page", "", "", "", NONE),
    say("save_custom_card", "Saved a custom card", "", "customCard", "id", NAME),
    say("start_session", "Started a session", "", "sitting", "", TITLE),
    say("session_step", "Moved on in a session", "", "sitting", "", TITLE),
    say("change_session", "Changed a session", "", "sitting", "", TITLE),
    say("save_session", "Saved a session to do again", "", "savedSession", "", NAME),
    // Calendar.
    say("create_event", "Added an event", "calendar", "event", "", TITLE),
    say("update_event", "Changed an event", "calendar", "event", "event_id", TITLE),
    say("delete_event", "Deleted an event", "calendar", "", "", TITLE),
    say("create_time_block", "Added a time block", "calendar", "block", "", TITLE),
    say("update_time_block", "Changed a time block", "calendar", "block", "block_id", TITLE),
    say("delete_time_block", "Deleted a time block", "calendar", "", "", TITLE),
    // Tasks, goals and trackers.
    say("create_project", "Added a project", "todo", "project", "", NAME),
    say("update_project", "Changed a project", "todo", "project", "project_id", NAME),
    say("delete_project", "Deleted a project", "todo", "", "", NAME),
    say("create_task", "Added a task", "todo", "task", "", TITLE),
    say("update_task", "Changed a task", "todo", "task", "task_id", TITLE),
    say("delete_task", "Deleted a task", "todo", "", "", TITLE),
    say("add_talking_point", "Added a talking point", "todo", "task", "", TITLE),
    say("prepare_task", "Prepared a task", "todo", "task", "task_id", TITLE),
    say("create_goal", "Added a goal", "todo", "goal", "", TITLE),
    say("update_goal", "Changed a goal", "todo", "goal", "goal_id", TITLE),
    say("delete_goal", "Deleted a goal", "todo", "", "", TITLE),
    say("set_purpose", "Filed under an area or goal", "todo", "", "", NAME),
    say("set_attention", "Changed how much attention a goal gets", "todo", "goal", "goal_id", NAME),
    say("write_plan", "Wrote the plan for a goal", "todo", "goal", "goal_id", NAME),
    say("set_plan_facts", "Updated what a goal’s plan goes by", "todo", "goal", "goal_id", NAME),
    say("plan_sessions", "Planned sessions for a goal", "todo", "goal", "goal_id", NAME),
    say("review_goal", "Reviewed a goal", "todo", "goal", "goal_id", NAME),
    say("start_experiment", "Started an experiment", "todo", "", "", NAME),
    say("conclude_experiment", "Finished an experiment", "todo", "", "", NAME),
    say("create_tracker", "Added a tracker", "todo", "tracker", "", NAME),
    say("log_reading", "Logged to a tracker", "todo", "reading", "", NAME),
    say("update_reading", "Changed a tracker entry", "todo", "reading", "reading_id", NAME),
    say("delete_reading", "Deleted a tracker entry", "todo", "", "", NAME),
    say("set_target", "Set a target", "todo", "tracker", "tracker_id", NAME),
    say("set_check_in", "Set a check-in", "todo", "tracker", "tracker_id", NAME),
    // Journal and notes.
    say("create_entry", "Added a journal entry", "journal", "entry", "", TITLE),
    say("update_entry", "Changed a journal entry", "journal", "entry", "entry_id", TITLE),
    say("delete_entry", "Deleted a journal entry", "journal", "", "", TITLE),
    say("write_own_journal", "Wrote in Jatayu’s journal", "journal", "entry", "", NONE),
    say("write_period_plan", "Wrote a plan", "journal", "entry", "plan_id", TITLE),
    say("agree_period_plan", "Agreed a plan", "journal", "entry", "plan_id", TITLE),
    say("review_period_plan", "Reviewed a plan", "journal", "entry", "plan_id", TITLE),
    say("write_month_review", "Wrote the month’s review", "journal", "", "", NONE),
    say("create_note", "Added a note", "notes", "note", "", TITLE),
    say("update_note", "Changed a note", "notes", "note", "note_id", TITLE),
    say("delete_note", "Deleted a note", "notes", "", "", TITLE),
    // Library.
    say("create_item", "Added to the library", "library", "item", "", TITLE),
    say("shelve_file", "Added a file to the library", "library", "item", "", &["name", "title"]),
    say("update_item", "Changed a library item", "library", "item", "item_id", TITLE),
    say("delete_item", "Deleted a library item", "library", "", "", TITLE),
    say("log_item", "Logged in the library", "library", "log", "", NAME),
    say("delete_log", "Deleted a library log", "library", "", "", NAME),
    // Routines and background work.
    say("create_routine", "Added a routine", "assistant", "routine", "", NAME),
    say("update_routine", "Changed a routine", "assistant", "routine", "routine_id", NAME),
    say("delete_routine", "Deleted a routine", "assistant", "", "", NAME),
    say("run_routine", "Started a routine", "assistant", "routineRun", "", NAME),
    say("set_brief", "Changed a brief", "assistant", "routine", "", NAME),
    say("start_research", "Started research", "assistant", "job", "", NAME),
    say("start_watch", "Started watching", "assistant", "job", "", NAME),
    say("start_project", "Started background work", "assistant", "job", "", NAME),
    say("update_job", "Changed background work", "assistant", "job", "job_id", NAME),
    say("report_progress", "Reported progress", "assistant", "job", "job_id", NAME),
    say("cancel_job", "Stopped background work", "assistant", "job", "job_id", NAME),
    // Suggestions, memory and skills.
    say("accept_proposal", "Accepted a suggestion", "assistant", "", "", NAME),
    say("decline_proposal", "Dismissed a suggestion", "assistant", "", "", NAME),
    say("remember", "Remembered something", "assistant", "memory", "", NAME),
    say("confirm_memory", "Confirmed a memory", "assistant", "memory", "", NAME),
    say("forget", "Forgot a memory", "assistant", "", "", NAME),
    say("file_memories", "Filed memories", "assistant", "", "", NAME),
    say("write_memory_topic", "Updated a memory topic", "assistant", "memoryTopic", "", NAME),
    say("merge_memories", "Merged memories", "assistant", "memory", "", NAME),
    say("retire_memory", "Retired a memory", "assistant", "", "", NAME),
    say("remove_memory_topic", "Removed a memory topic", "assistant", "", "", NAME),
    say("test_prediction", "Checked a memory", "assistant", "memory", "", NAME),
    say("mark_raised", "Noted that a memory came up", "assistant", "memory", "", NAME),
    say("reject_memory", "Set a memory aside", "assistant", "memory", "", NAME),
    say("update_profile", "Updated your profile", "assistant", "", "", NONE),
    say("create_skill", "Added a skill", "assistant", "skill", "", NAME),
    say("update_skill", "Changed a skill", "assistant", "skill", "skill_id", NAME),
    say("delete_skill", "Deleted a skill", "assistant", "", "", NAME),
    say("write_picture", "Updated Jatayu’s picture of you", "assistant", "note", "", NONE),
    say("set_priority", "Changed your priorities", "assistant", "", "", NONE),
    say("set_next_wake", "Chose when to look again", "assistant", "", "", NONE),
    say("add_pause", "Added a pause", "assistant", "", "", NONE),
    say("offer_feedback", "Offered you feedback", "assistant", "", "", NONE),
    say("settle_feedback", "Closed a piece of feedback", "assistant", "", "", NONE),
    say("set_growth_focus", "Changed what you’re working on", "assistant", "", "", NONE),
    say("set_week_theme", "Set the week’s theme", "assistant", "", "", &["theme"]),
    // Mail.
    say("draft_reply", "Drafted a reply", "mail", "draft", "", NAME),
    say("draft_message", "Drafted mail", "mail", "draft", "", NAME),
    say("update_draft", "Changed a draft", "mail", "draft", "draft_id", NAME),
    say("discard_draft", "Discarded a draft", "mail", "", "", NAME),
    say("mark_read", "Marked mail as read", "mail", "thread", "thread_id", NAME),
    say("mark_unread", "Marked mail as unread", "mail", "thread", "thread_id", NAME),
    say("star_thread", "Starred mail", "mail", "thread", "thread_id", NAME),
    say("unstar_thread", "Unstarred mail", "mail", "thread", "thread_id", NAME),
    say("label_thread", "Changed the labels on mail", "mail", "thread", "thread_id", NAME),
    say("move_thread", "Moved mail", "mail", "thread", "thread_id", NAME),
    say("snooze_thread", "Snoozed mail", "mail", "thread", "thread_id", NAME),
    say("unsnooze_thread", "Unsnoozed mail", "mail", "thread", "thread_id", NAME),
    say("archive_thread", "Archived mail", "mail", "thread", "thread_id", NAME),
    say("trash_thread", "Moved mail to Trash", "mail", "thread", "thread_id", NAME),
    say("send_draft", "Sent mail", "mail", "thread", "", NAME),
    say("respond_to_invite", "Answered an invitation", "mail", "thread", "", NAME),
    say("save_mail_category", "Saved a mail category", "mail", "", "", NAME),
    say("delete_mail_category", "Deleted a mail category", "mail", "", "", NAME),
    say("file_mail_from", "Filed mail from a sender", "mail", "", "", NAME),
    say("screen_sender", "Screened a sender", "mail", "", "", NAME),
    // Money.
    say("categorize_transactions", "Sorted transactions", "money", "", "", NONE),
    say("update_transactions", "Changed transactions", "money", "", "", NONE),
    say("set_budget", "Set a budget", "money", "moneyCategory", "", NAME),
    say("create_money_rule", "Added a money rule", "money", "moneyRule", "", NAME),
    say("mark_subscription", "Marked a subscription", "money", "", "", NONE),
    say("save_stock", "Saved a stock", "money", "", "", NAME),
    say("remove_stock", "Removed a stock", "money", "", "", NAME),
    // Feed.
    say("follow_source", "Followed a source", "feed", "newsSource", "", NAME),
    say("unfollow_source", "Unfollowed a source", "feed", "", "", NAME),
    say("follow_podcast", "Followed a show", "feed", "newsSource", "", NAME),
    say("mark_stories_read", "Marked stories as read", "feed", "", "", NONE),
    say("save_story", "Saved a story", "feed", "story", "story_id", NAME),
    say("add_to_up_next", "Added to Up Next", "feed", "", "", NAME),
    say("remove_from_up_next", "Removed from Up Next", "feed", "", "", NAME),
    // Files.
    say("save_file", "Saved a file", "files", "file", "", NAME),
    say("organize_files", "Organized files", "files", "", "", NAME),
    say("trash_files", "Deleted files", "files", "", "", NAME),
    say("make_document", "Made a document", "files", "file", "", NAME),
    say("make_presentation", "Made a presentation", "files", "file", "", NAME),
    say("make_spreadsheet", "Made a spreadsheet", "files", "file", "", NAME),
    say("edit_document", "Changed a document", "files", "file", "file_id", NAME),
    say("edit_spreadsheet", "Changed a spreadsheet", "files", "file", "file_id", NAME),
    // Health.
    say("log_meal", "Logged a meal", "health", "meal", "", NAME),
    say("check_in_body", "Logged a body check-in", "health", "bodyCheckin", "", NONE),
    say("log_dose", "Logged a dose", "health", "dose", "", NAME),
    say("log_health_reading", "Logged a health reading", "health", "", "", NAME),
    say("add_lab_result", "Added a lab result", "health", "labResult", "", NAME),
    say("log_sets", "Logged exercise", "health", "workout", "", NAME),
    say("log_mood", "Logged a mood", "health", "healthEntry", "", NONE),
    say("log_meditation", "Logged meditation", "health", "", "", NAME),
    say("log_pain", "Logged pain", "health", "healthEntry", "", NAME),
    say("set_injury", "Updated an injury", "health", "healthEntry", "", NAME),
    // Practice.
    say("add_practice_cards", "Added practice cards", "practice", "", "", NONE),
    say("make_practice_set", "Started a set of practice cards", "practice", "practiceItem", "", NAME),
    say("add_practice_case", "Added a practice case", "practice", "practiceItem", "", NAME),
    say("record_practice_answer", "Recorded a practice answer", "practice", "practiceItem", "", NONE),
    // Recently deleted.
    say("restore_deleted", "Restored from Recently deleted", "", "", "", NAME),
];

/// What the record says of a finished call of the catalogue's tool `tool`.
/// `None` for a read, and for a call whose result says it changed nothing.
pub fn activity_line(tool: &str, args: &Value, result: &Value) -> Option<ActivityLine> {
    let effect = find(tool)?.effect;
    if effect == Effect::Read {
        return None;
    }
    let row = SAYS.iter().find(|row| row.tool == tool)?;
    let action = word(result, "action");
    if matches!(action, "unchanged" | "already_started")
        || result.get("ok").and_then(Value::as_bool) == Some(false)
    {
        return None;
    }
    let name = row.name.iter().find_map(|key| name_in(result, key).or_else(|| name_in(args, key)));
    // Only left for them to approve: nothing was sent or done yet.
    if action == "proposed" {
        let says = if tool == "send_draft" {
            "Left mail for you to approve"
        } else {
            "Left you a suggestion"
        };
        return Some(ActivityLine {
            text: named(says, name.as_deref()),
            app: row.app,
            record: None,
            weighty: false,
        });
    }

    let text = special(tool, args, result, name.as_deref())
        .unwrap_or_else(|| named(row.says, name.as_deref()));
    // A thread a draft or an invitation belongs to is what there is to open.
    let id_key =
        if row.kind == "thread" && result.get("thread_id").is_some() { "thread_id" } else { "id" };
    let id = match tool {
        // What was sent is no longer a draft, and may answer no thread.
        "send_draft" => result.get("thread_id").and_then(Value::as_str),
        _ => [(result, id_key), (args, row.id)]
            .into_iter()
            .find_map(|(from, key)| from.get(key).and_then(Value::as_str)),
    };
    let record = id
        .filter(|id| !row.kind.is_empty() && !id.is_empty())
        .map(|id| ActivityRecord { kind: row.kind.into(), id: id.into() });

    let guests = ["invited", "guests"]
        .iter()
        .any(|key| result.get(*key).and_then(Value::as_array).is_some_and(|a| !a.is_empty()));
    let weighty = matches!(effect, Effect::Destructive | Effect::Outward)
        || guests
        || tool == "trash_thread"
        || (tool == "screen_sender" && action == "blocked");
    Some(ActivityLine { text, app: row.app, record, weighty })
}

/// The sentences a row of the table cannot say.
fn special(tool: &str, args: &Value, result: &Value, name: Option<&str>) -> Option<String> {
    let action = word(result, "action");
    let count = result.get("count").and_then(Value::as_u64);
    let counted = |verb: &str, one: &str, many: &str| match count {
        Some(1) => Some(format!("{verb} 1 {one}")),
        Some(n) if n > 1 => Some(format!("{verb} {n} {many}")),
        _ => None,
    };
    let moved = |date: &str| {
        let to = when(word(args, date), word(args, "start_time"))?;
        Some(match name {
            Some(name) => format!("Moved “{name}” to {to}"),
            None => format!("Moved to {to}"),
        })
    };
    match tool {
        "update_task" => match word(args, "status") {
            "done" => Some(named("Finished a task", name)),
            "cancelled" => Some(named("Canceled a task", name)),
            _ => moved("due_date"),
        },
        "update_event" | "update_time_block" => moved("date"),
        // Who it went to says more than what it was about.
        "send_draft" => {
            let to: Vec<String> = result
                .get("to")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(Value::as_str)
                .map(|who| clip(&strip_hidden(who), NAME_CHARS))
                .filter(|who| !who.is_empty())
                .collect();
            match to.as_slice() {
                [] => None,
                [one] => Some(format!("Sent mail to {one}")),
                [first, second] => Some(format!("Sent mail to {first} and {second}")),
                [first, rest @ ..] => {
                    Some(format!("Sent mail to {first} and {} others", rest.len()))
                }
            }
        }
        "respond_to_invite" => {
            let says = match action {
                "accepted" => "Accepted an invitation",
                "tentatively accepted" => "Answered Maybe to an invitation",
                "declined" => "Declined an invitation",
                _ => return None,
            };
            Some(named(says, name))
        }
        "screen_sender" => {
            let says = match action {
                "blocked" => "Blocked mail from",
                "allowed" | "allowed_organisation" | "kept" => "Allowed mail from",
                _ => return None,
            };
            name.map(|who| format!("{says} {who}"))
        }
        "file_mail_from" => {
            let under = name_in(result, "category")?;
            name.map(|who| format!("Filed mail from {who} under {under}"))
        }
        "categorize_transactions" => counted("Sorted", "transaction", "transactions"),
        "update_transactions" => counted("Changed", "transaction", "transactions"),
        "mark_stories_read" => match count {
            Some(1) => Some("Marked 1 story as read".into()),
            Some(n) if n > 1 => Some(format!("Marked {n} stories as read")),
            _ => None,
        },
        "set_budget" if action == "removed" => Some(named("Removed a budget", name)),
        "save_story" if action == "unsaved" => Some(named("Unsaved a story", name)),
        "mark_subscription" => {
            let payee = result.get("untrusted_text").and_then(|t| name_in(t, "payee"));
            Some(named("Marked a subscription", payee.as_deref()))
        }
        _ => None,
    }
}

/// “says, “name””, or just what was done.
fn named(says: &str, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{says}, “{name}”"),
        None => says.to_string(),
    }
}

fn word<'a>(from: &'a Value, key: &str) -> &'a str {
    from.get(key).and_then(Value::as_str).unwrap_or_default().trim()
}

/// A thing's name under `key`: on one line, cut short, and never an id.
fn name_in(from: &Value, key: &str) -> Option<String> {
    let said = strip_hidden(word(from, key));
    let said = clip(&said, NAME_CHARS);
    (!said.is_empty() && uuid::Uuid::parse_str(&said).is_err()).then_some(said)
}

/// A day and a time as a person says them: “Thu, Dec 5, 3 PM”.
fn when(date: &str, time: &str) -> Option<String> {
    let day = date.parse::<Date>().ok().map(|d| d.strftime("%a, %b %-d").to_string());
    let time = time.parse::<Time>().ok().map(|t| {
        let form = if t.minute() == 0 { "%-I %p" } else { "%-I:%M %p" };
        t.strftime(form).to_string()
    });
    match (day, time) {
        (Some(day), Some(time)) => Some(format!("{day}, {time}")),
        (day, time) => day.or(time),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_tool_that_writes_has_a_sentence_and_no_read_does() {
        let mut without = Vec::new();
        for tool in super::super::catalog() {
            let line = activity_line(tool.name, &json!({}), &json!({}));
            if tool.effect == Effect::Read {
                assert_eq!(line, None, "{}", tool.name);
            } else if line.is_none() {
                without.push(tool.name);
            }
        }
        assert!(without.is_empty(), "no line in `SAYS` for {without:?}");
        for row in SAYS {
            assert!(find(row.tool).is_some(), "{} is not a tool", row.tool);
        }
    }

    #[test]
    fn a_sentence_names_the_thing_and_never_an_id() {
        let id = "0192f8b2-0000-7000-8000-000000000000";
        let line = activity_line(
            "create_task",
            &json!({}),
            &json!({ "action": "created", "name": "Call the bank", "id": id }),
        )
        .unwrap();
        assert_eq!(line.text, "Added a task, “Call the bank”");
        assert_eq!((line.app, line.weighty), ("todo", false));
        assert_eq!(line.record, Some(ActivityRecord { kind: "task".into(), id: id.into() }));

        let line = activity_line(
            "update_event",
            &json!({ "date": "2026-12-31", "start_time": "15:00" }),
            &json!({ "action": "updated", "name": "Dentist", "id": id }),
        )
        .unwrap();
        assert_eq!(line.text, "Moved “Dentist” to Thu, Dec 31, 3 PM");

        let sent = json!({ "action": "queued to send", "name": "Lunch", "to": ["Ana Costa"] });
        let line = activity_line("send_draft", &json!({ "draft_id": id }), &sent).unwrap();
        assert_eq!((line.text.as_str(), line.weighty), ("Sent mail to Ana Costa", true));
        assert_eq!(line.record, None);

        let line = activity_line("delete_note", &json!({ "note_id": id }), &json!({ "name": id }))
            .unwrap();
        assert_eq!((line.text.as_str(), line.weighty), ("Deleted a note", true));

        assert_eq!(
            activity_line("start_research", &json!({}), &json!({ "action": "already_started" })),
            None
        );
    }
}
