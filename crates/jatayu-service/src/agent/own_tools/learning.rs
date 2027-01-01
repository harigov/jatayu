//! Undoing by asking, saying how a prompt that learns should go, and looking
//! back over what happened: `list_changes`, `undo_change`, `save_my_line` and
//! `list_activity`. See `docs/plans/learned-prompts.md` and
//! `docs/plans/activity.md`.
//!
//! Declared here because undoing an event is a change on its calendar's server
//! and a mail lesson lets go of the replies written ahead, neither of which the
//! core can do. Offered only in a chat somebody is having, never to a run
//! nobody watches, and -- not being in the catalogue -- never over MCP.

use super::*;
use crate::agent::service_tools::{Gate, ServiceTool, plain, text_of};
use crate::ctx::{Caller, Ctx, Scope};
use crate::events::{Change, Op};
use jatayu_core::ChangeId;
use jatayu_core::agent::changes::{ChangeQuery, RecordRef};
use jatayu_core::learning::Learnable;
use jatayu_core::learning::told::change_line;

pub(in crate::agent) const LIST_CHANGES: &str = "list_changes";
pub(in crate::agent) const UNDO_CHANGE: &str = "undo_change";
pub(in crate::agent) const SAVE_MY_LINE: &str = "save_my_line";

/// How far back `list_changes` looks when it is not told: as long as a change
/// to their things can be undone.
const DEFAULT_DAYS: i64 = jatayu_core::agent::changes::CHANGE_DAYS;
/// The furthest: as long as a version of a section is kept.
const MOST_DAYS: i64 = jatayu_core::learning::KEEP_DAYS;

/// What was undone, in the first line of it.
fn undone_line(tool: &str, result: &Value) -> String {
    let first = |key: &str| result.get(key).and_then(|v| v.get(0)).and_then(Value::as_str);
    match first("out").or_else(|| first("back")) {
        Some(line) => format!("undone: {line}").chars().take(120).collect(),
        None => plain(tool, result),
    }
}

fn saved_line(_: &str, result: &Value) -> String {
    text_of(result, "name").to_string()
}

/// What is so about each tool here: see [`ServiceTool`]. Undoing is never asked
/// about: they asked for it, and it can only put back what was there before
/// Jatayu changed it.
pub(in crate::agent) const LEARNING_SPECS: &[ServiceTool] = &[
    ServiceTool::new(LIST_CHANGES, Effect::Read, Gate::Runs, plain).alongside(),
    ServiceTool::new(LIST_ACTIVITY, Effect::Read, Gate::Runs, plain).alongside(),
    ServiceTool::new(UNDO_CHANGE, Effect::Write, Gate::Runs, undone_line),
    ServiceTool::new(SAVE_MY_LINE, Effect::Write, Gate::Keep, saved_line),
];

/// One lesson, or one whole rewrite, as `list_changes` names it:
/// `lesson:mailReplies:3` or `lesson:mailReplies:3:2`, the change counted
/// from 1. Answers the change's place from 0.
fn lesson_named(id: &str) -> Option<(Learnable, u32, Option<usize>)> {
    let mut parts = id.trim().strip_prefix("lesson:")?.split(':');
    let prompt = Learnable::parse(parts.next()?)?;
    let version = parts.next()?.parse().ok()?;
    let change = match parts.next() {
        Some(n) => Some(n.parse::<usize>().ok()?.checked_sub(1)?),
        None => None,
    };
    parts.next().is_none().then_some((prompt, version, change))
}

/// The domain a prompt learns from, so that a turn kept from it is told
/// nothing of what was learned there.
fn learns_from(prompt: Learnable) -> tools::Domain {
    match prompt {
        Learnable::MeetingSteps => tools::Domain::Meetings,
        Learnable::MailReplies => tools::Domain::Mail,
        Learnable::DayPlan => tools::Domain::Calendars,
        Learnable::WeekPlan => tools::Domain::Journals,
        Learnable::Suggestions => tools::Domain::Tasks,
    }
}

/// Whether a turn kept from `withheld` may be told of a change that touched
/// `records`. A memory may have been written from any domain, so a turn kept
/// from anything is told of none.
fn may_be_told(withheld: &[tools::Domain], records: &[RecordRef]) -> bool {
    records.iter().all(|record| {
        let domain = match record {
            RecordRef::Memory(_) | RecordRef::MemoryTopic(_) => {
                return withheld.is_empty();
            }
            RecordRef::Task(_) => tools::Domain::Tasks,
            RecordRef::Block(_) | RecordRef::Event(_) => tools::Domain::Calendars,
            RecordRef::Note(_) => tools::Domain::Notes,
            RecordRef::Goal(_) => tools::Domain::Purpose,
        };
        !withheld.contains(&domain)
    })
}

/// What these tools work with: one turn's.
#[derive(Clone)]
pub(in crate::agent) struct LearningHere {
    pub(in crate::agent) service: Arc<Service>,
    pub(in crate::agent) vault: Arc<Vault>,
    pub(in crate::agent) conversation: ConversationId,
    pub(in crate::agent) withheld: Vec<tools::Domain>,
}

pub(in crate::agent) fn learning_tools(here: LearningHere) -> Vec<PortableDynamicTool> {
    let mut tools = vec![list_changes_tool(here.clone())];
    // The record holds lines from every app, so a turn kept from any of them
    // is not offered it.
    if here.withheld.is_empty() {
        tools.push(list_activity_tool(here.service.clone(), here.vault.clone()));
    }
    tools.push(undo_change_tool(here.clone()));
    tools.push(save_my_line_tool(here));
    tools
}

fn failed(e: CommandError) -> ToolExecutionError {
    ToolExecutionError::other(e.message)
}

fn announce_learned(service: &Service) {
    service.events().changed(Change::new(Kind::Learned, Op::Updated));
}

fn list_changes_tool(here: LearningHere) -> PortableDynamicTool {
    PortableDynamicTool::new(
        LIST_CHANGES,
        "What Jatayu changed on its own lately, newest first, from both places: `lessons`, the \
         lines it learned about how they like their meeting tasks, mail replies, day plans, week \
         plans and suggestions, and `changes`, what its runs did to their tasks, calendar, goals \
         and memory. Each has an id that undo_change takes. Call it when they say \"undo that\" \
         or \"stop doing that\", or ask what changed or why you started doing something -- and \
         for \"undo that\" about a brief's \"What Jatayu learned\", where the ids are. If more \
         than one could be meant, list them and ask which.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "days": {
                    "type": "integer",
                    "description": "How far back to look, up to 365. 30 when left out."
                }
            },
            "additionalProperties": false
        }),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let days = arguments.get("days").and_then(Value::as_i64).unwrap_or(DEFAULT_DAYS);
                let now = here.service.now();
                let answer = crate::service::blocking(move || {
                    Ok(listed(&here.vault, &here.withheld, days.clamp(1, MOST_DAYS), now)?)
                })
                .await
                .map_err(failed)?;
                Ok(ToolOutput::json(answer))
            })
        },
    )
}

/// What `list_changes` answers. Blocking.
fn listed(
    vault: &Vault,
    withheld: &[tools::Domain],
    days: i64,
    now: jiff::Timestamp,
) -> jatayu_core::Result<Value> {
    let since = now - jiff::SignedDuration::from_hours(24 * days);
    let mut versions = Vec::new();
    for prompt in Learnable::ALL {
        if withheld.contains(&learns_from(prompt)) {
            continue;
        }
        for version in vault.learned(prompt)?.versions {
            if version.told_at < since || version.undone_at.is_some() {
                continue;
            }
            let whole = format!("lesson:{}:{}", prompt.as_str(), version.number);
            let changes: Vec<Value> = version
                .changes
                .iter()
                .enumerate()
                .filter(|(_, c)| c.undone_at.is_none())
                .map(|(i, c)| {
                    serde_json::json!({
                        "id": format!("{whole}:{}", i + 1),
                        "said": change_line(c),
                    })
                })
                .collect();
            if changes.is_empty() {
                continue;
            }
            versions.push((
                version.told_at,
                serde_json::json!({
                    "id": whole,
                    "for": prompt.spec().name,
                    "at": version.told_at.to_string(),
                    "changes": changes,
                }),
            ));
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.0));
    let lessons: Vec<Value> = versions.into_iter().map(|(_, v)| v).collect();
    let query = ChangeQuery { since: Some(since), ..ChangeQuery::default() };
    let changes: Vec<Value> = vault
        .changes(&query)?
        .into_iter()
        .filter(|c| may_be_told(withheld, &c.records()))
        .map(|c| {
            serde_json::json!({
                "id": c.id.to_string(),
                "at": c.at.to_string(),
                "what": c.summary,
                "why": c.why,
            })
        })
        .collect();
    Ok(serde_json::json!({
        "count": lessons.len() + changes.len(),
        "lessons": lessons,
        "changes": changes,
    }))
}

fn undo_change_tool(here: LearningHere) -> PortableDynamicTool {
    PortableDynamicTool::new(
        UNDO_CHANGE,
        "Undo one thing Jatayu changed on its own, by its id from list_changes: one learned \
         line, a whole rewrite of what was learned, or a change its runs made to their things. \
         Call it when they say \"undo that\" or \"stop doing that\" and it is clear which is \
         meant; otherwise list_changes first and ask. They asked, so it is done at once: say \
         what was taken out and what is back.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "An id from list_changes, as given." }
            },
            "required": ["id"],
            "additionalProperties": false
        }),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let id = arguments.get("id").and_then(Value::as_str).unwrap_or_default().trim();
                let answer = if id.starts_with("lesson:") {
                    undo_lesson(&here, id).await?
                } else {
                    undo_logged(&here, id).await?
                };
                Ok(ToolOutput::json(answer))
            })
        },
    )
}

fn no_such_change() -> ToolExecutionError {
    ToolExecutionError::invalid_args(
        "undo_change: there is no change with that id. Call list_changes and use one from it.",
    )
}

async fn undo_lesson(here: &LearningHere, id: &str) -> Result<Value, ToolExecutionError> {
    let (prompt, version, change) = lesson_named(id)
        .filter(|(prompt, ..)| !here.withheld.contains(&learns_from(*prompt)))
        .ok_or_else(no_such_change)?;
    let undone =
        crate::domains::learning::change(&here.service, &here.vault, prompt, move |l, now| {
            l.undo(version, change, now)
        })
        .await
        .map_err(failed)?;
    announce_learned(&here.service);
    let mut answer = serde_json::json!({
        "action": "undone",
        "kind": "lesson",
        "name": prompt.spec().name,
        "out": undone.out,
        "back": undone.back,
        "rewrites": undone.rewrites,
    });
    if undone.rewrites {
        answer["note"] =
            serde_json::json!("The rest of the line that was taken out is written again tonight.");
    }
    Ok(answer)
}

/// A change in the log, undone by the very command the app's Undo calls, which
/// puts an event back on its server and announces what it touched.
async fn undo_logged(here: &LearningHere, id: &str) -> Result<Value, ToolExecutionError> {
    let change_id: ChangeId = id.parse().map_err(|_| no_such_change())?;
    let vault = here.vault.clone();
    let found =
        crate::service::blocking(move || Ok(vault.change(change_id)?)).await.map_err(failed)?;
    if !may_be_told(&here.withheld, &found.records()) {
        return Err(no_such_change());
    }
    let command = crate::command::find("undo_change")
        .ok_or_else(|| ToolExecutionError::other("undo_change: it cannot be done here"))?;
    let ctx = Ctx {
        caller: Caller::Assistant(here.conversation.to_string()),
        scopes: vec![Scope::Agent],
        ..Ctx::local()
    };
    command
        .invoke(here.service.clone(), ctx, serde_json::json!({ "id": change_id }))
        .await
        .map_err(failed)?;
    Ok(serde_json::json!({
        "action": "undone",
        "kind": "change",
        "name": found.summary,
    }))
}

fn save_my_line_tool(here: LearningHere) -> PortableDynamicTool {
    PortableDynamicTool::new(
        SAVE_MY_LINE,
        "Keep a line in their own words that one of these always follows from now on: \
         meetingSteps (their next steps from a meeting made into tasks), mailReplies (replies \
         suggested to mail), dayPlan (when things go in their day), weekPlan (the first draft of \
         a week's plan), suggestions (what you suggest to them unasked). Call it when they say \
         \"from now on\", \"always\" or \"never\" about one of those five, e.g. \"always leave \
         Friday afternoons clear when you plan my week\". For anything else use remember.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "prompt": {
                    "type": "string",
                    "enum": Learnable::ALL.map(Learnable::as_str),
                    "description": "Which of the five the line is for."
                },
                "text": {
                    "type": "string",
                    "description": "The line, as they said it, in one sentence."
                }
            },
            "required": ["prompt", "text"],
            "additionalProperties": false
        }),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let word = |key: &str| arguments.get(key).and_then(Value::as_str);
                let prompt = word("prompt").and_then(Learnable::parse).ok_or_else(|| {
                    ToolExecutionError::invalid_args(
                        "save_my_line: `prompt` is one of meetingSteps, mailReplies, dayPlan, \
                         weekPlan and suggestions.",
                    )
                })?;
                if here.withheld.contains(&learns_from(prompt)) {
                    return Err(ToolExecutionError::invalid_args(
                        "save_my_line: you may not change that one here.",
                    ));
                }
                let text = word("text").unwrap_or_default().to_string();
                let said = text.clone();
                crate::domains::learning::change(
                    &here.service,
                    &here.vault,
                    prompt,
                    move |l, now| l.add_own(&text, now),
                )
                .await
                .map_err(failed)?;
                announce_learned(&here.service);
                Ok(ToolOutput::json(serde_json::json!({
                    "action": "saved",
                    "kind": "line",
                    "name": said.trim(),
                    "for": prompt.spec().name,
                })))
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::Task;
    use jatayu_core::agent::changes::{ChangeArea, ChangeDraft};
    use jatayu_core::learning::{Change as LineChange, Lesson, LessonChange, Rewrite};

    /// A vault with one lesson in force and one task a run made.
    fn seeded() -> (LearningHere, jatayu_core::TaskId, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig { password: None, ..Default::default() },
        )
        .unwrap();
        let service = Arc::new(Service::new());
        let vault = service.set(vault);
        let now = service.now();
        let line = Lesson {
            id: jatayu_core::LessonId::new(),
            text: "Focus before ten".into(),
            why: "You moved them.".into(),
            since: now,
            cases: Vec::new(),
            from: Vec::new(),
        };
        let change = LessonChange {
            kind: LineChange::New,
            before: Vec::new(),
            after: Some(line.clone()),
            said: "Focus goes before ten.".into(),
            why: String::new(),
            undone_at: None,
        };
        vault
            .change_learned(Learnable::DayPlan, |learned| {
                let rewrite = Rewrite { lines: vec![line], changes: vec![change], same: 0 };
                learned.offer(rewrite, None, now);
                assert!(learned.tell(now, now));
                Ok(())
            })
            .unwrap();
        let task = Task::new("Draft the plan");
        vault.save_task(&task).unwrap();
        vault
            .record_change(
                None,
                ChangeDraft {
                    tool: "create_task".into(),
                    area: ChangeArea::Schedule,
                    summary: "Added a task".into(),
                    why: String::new(),
                    before: Vec::new(),
                    created: vec![RecordRef::Task(task.id)],
                    event: None,
                },
            )
            .unwrap();
        let here = LearningHere {
            service,
            vault,
            conversation: ConversationId::new(),
            withheld: Vec::new(),
        };
        (here, task.id, dir)
    }

    async fn run(tool: PortableDynamicTool, arguments: Value) -> Value {
        tool.execute(arguments).await.unwrap().as_json().unwrap().clone()
    }

    #[test]
    fn a_lesson_is_named_by_prompt_version_and_change_from_one() {
        assert_eq!(lesson_named("lesson:mailReplies:3"), Some((Learnable::MailReplies, 3, None)));
        assert_eq!(lesson_named("lesson:dayPlan:1:2"), Some((Learnable::DayPlan, 1, Some(1))));
        for other in ["lesson:dayPlan:1:0", "lesson:nothing:1", "lesson:dayPlan", "mailReplies:3"] {
            assert_eq!(lesson_named(other), None, "{other}");
        }
    }

    #[tokio::test]
    async fn both_kinds_of_change_are_listed_and_each_is_undone_by_its_id() {
        let (here, task, _dir) = seeded();
        let listed = run(list_changes_tool(here.clone()), serde_json::json!({})).await;
        assert_eq!(listed["count"], 2);
        assert_eq!(listed["lessons"][0]["id"], "lesson:dayPlan:1");
        assert_eq!(listed["lessons"][0]["changes"][0]["id"], "lesson:dayPlan:1:1");
        assert_eq!(listed["changes"][0]["what"], "Added a task");

        let id = serde_json::json!({ "id": "lesson:dayPlan:1:1" });
        let undone = run(undo_change_tool(here.clone()), id).await;
        assert_eq!(undone["out"], serde_json::json!(["Focus before ten"]));
        assert!(here.vault.learned(Learnable::DayPlan).unwrap().lines.is_empty());

        let id = serde_json::json!({ "id": listed["changes"][0]["id"] });
        run(undo_change_tool(here.clone()), id).await;
        assert!(here.vault.task(task).is_err());

        let listed = run(list_changes_tool(here), serde_json::json!({})).await;
        assert_eq!(listed["count"], 0);
    }

    #[tokio::test]
    async fn a_line_of_theirs_is_saved_for_the_prompt_named() {
        let (here, _, _dir) = seeded();
        let arguments = serde_json::json!({
            "prompt": "weekPlan",
            "text": "Leave Friday afternoons clear",
        });
        run(save_my_line_tool(here.clone()), arguments).await;
        let own = here.vault.learned(Learnable::WeekPlan).unwrap().own;
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].text, "Leave Friday afternoons clear");

        let other = serde_json::json!({ "prompt": "cooking", "text": "Less salt" });
        assert!(save_my_line_tool(here).execute(other).await.is_err());
    }
}
