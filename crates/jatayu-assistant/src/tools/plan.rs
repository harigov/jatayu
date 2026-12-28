//! Tools for goals, their plans, sessions, reviews and experiments -- see
//! `docs/plans/goals-and-plans.md`.
//!
//! How much attention a goal gets, its plan prose and guardrails, its targets
//! and starting an experiment are the person's to decide, so those tools are
//! refused while nobody is watching. Facts, sessions, reviews and experiment
//! verdicts are the assistant's own work: a dream writes them directly when it
//! names them in its `Drafting::direct`, each logged as a
//! [`Change`](jatayu_core::agent::changes::Change) with the goal as it was.

use jiff::civil::{Date, Time};
use serde_json::{Value, json};

use super::{
    Args, Hears, Keeps, Tool, ToolContext, access, day, flag, list, log_change, one_of, schema,
    text,
};
use jatayu_core::agent::changes::{Before, ChangeArea, RecordRef};
use jatayu_core::error::{Error, Result};
use jatayu_core::health::Activity;
use jatayu_core::id::{GoalId, MedicationId, SkillId, TaskId, TrackerId};
use jatayu_core::plan::{
    Attention, Baseline, Experiment, ExperimentChange, ExperimentDraft, ExperimentOutcome,
    ExperimentStatus, ExperimentUpdate, Exposure, FactEdit, MAX_FACT_KEY_CHARS,
    MAX_FACT_VALUE_CHARS, MAX_GUARDRAILS_CHARS, MAX_PLAN_CHARS, MAX_QUESTION_CHARS,
    MAX_VERDICT_CHARS, PlanEdit, PlannedSession, SessionPlan, Verdict,
};
use jatayu_core::purpose::{Forecast, Goal, GoalReview, MAX_REVIEW_CHARS};
use jatayu_core::store::purpose::GoalQuery;
use jatayu_core::task::SessionItem;

const GOAL_ARG: &str = "A goal's id, or its exact title.";
const FORECASTS: &[&str; 3] = &["on_track", "at_risk", "off_track"];
const ATTENTIONS: &[&str; 3] = &["quiet", "nudge", "push"];
const OUTCOMES: &[&str; 3] = &["helped", "did_not", "inconclusive"];

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::Saved),
        ..tool!(
            "goal_progress",
            Read,
            Purpose,
            schema(vec![("goal", text(GOAL_ARG))], &["goal"]),
            "Where a goal stands, in words: how much attention it gets, its why, each measure \
             against the goal's targets (with the check-in question where it has one), this \
             week's sessions planned and done with their minutes, its open tasks and those \
             finished this week, the weeks left, its plan (prose, guardrails, facts and how far \
             sessions are planned), its last three reviews and its experiments. Weeks run \
             Monday to Sunday. Read it before advising on a goal, changing its plan, reviewing \
             it or concluding an experiment.",
            run_goal_progress
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "set_attention",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "attention",
                        one_of(
                            "quiet (counts only), nudge (writes sessions that follow the plan \
                             and moves one that will not happen) or push (also chases when \
                             they slip).",
                            ATTENTIONS
                        )
                    ),
                ],
                &["goal", "attention"]
            ),
            "Set how much attention the assistant gives a goal: quiet counts only, nudge writes \
             sessions that follow the approved plan and moves the ones that will not happen, \
             telling them; push also chases when they slip. Only in a conversation with them; a run nobody is \
             watching cannot change it. Strategy changes still need the person on every \
             setting.",
            run_set_attention
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "write_plan",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "prose",
                        text(
                            "The plan in Markdown: why, the rhythm, the next milestones with \
                             dates, what to do when it slips. Leave it out to keep what is there."
                        )
                    ),
                    (
                        "guardrails",
                        text(
                            "The limits nobody should have to repeat: days that are free, how \
                             often, what never to exceed. Leave it out to keep what is there."
                        )
                    ),
                    ("skill", text("The name of the skill that knows this kind of goal.")),
                    (
                        "reason",
                        text("Why the plan or its guardrails changed, in one or two sentences.")
                    ),
                ],
                &["goal", "reason"]
            ),
            "Write or change a goal's plan prose and/or guardrails, keeping the old strategy in \
             the plan's versions with the reason. Give prose, guardrails, a skill or any \
             combination; omitted fields stay as they are. The kickoff conversation uses this \
             once the plan is agreed. At most 8,000 characters of prose and 1,000 of \
             guardrails. Only in a conversation with them: strategy changes need the person.",
            run_write_plan
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "set_plan_facts",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "facts",
                        json!({
                            "type": "array",
                            "description": "The facts to set or remove. Give the numbers the \
                                plan works from -- working weights, this week's distance, the \
                                current chapter.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "key": {
                                        "type": "string",
                                        "description": "What the fact is called, e.g. 'Squat' \
                                            or 'Long run'.",
                                    },
                                    "value": {
                                        "type": "string",
                                        "description": "The new value, e.g. '82.5 kg'. Omit \
                                            or pass null to remove the fact.",
                                    },
                                },
                                "required": ["key"],
                                "additionalProperties": false,
                            },
                        })
                    ),
                    ("reason", text("Why the facts changed, with the numbers that say so.")),
                ],
                &["goal", "facts", "reason"]
            ),
            "Set or remove the numbers a goal's plan works from, each change logged in the fact \
             log with the reason. Work every number out with calculate first. A change to a \
             fact is not a new plan version. May run directly in a dream; in a conversation it \
             is the same call.",
            run_set_plan_facts
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "plan_sessions",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "sessions",
                        json!({
                            "type": "array",
                            "description": "The sessions to write, in order. Each becomes a \
                                session task of the goal with origin Plan.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "title": {
                                        "type": "string",
                                        "description": "What the session is, e.g. 'Lower body: \
                                            squats and hinge'.",
                                    },
                                    "date": {
                                        "type": "string",
                                        "description": "The day it is on. Format: YYYY-MM-DD.",
                                    },
                                    "time": {
                                        "type": "string",
                                        "description": "Optional start time, HH:MM in \
                                            24-hour time.",
                                    },
                                    "minutes": {
                                        "type": "integer",
                                        "description": "Optional expected length in minutes.",
                                    },
                                    "items": {
                                        "type": "array",
                                        "description": "What the session holds, in order.",
                                        "items": {
                                            "type": "object",
                                            "properties": {
                                                "what": {
                                                    "type": "string",
                                                    "description": "The movement or task, e.g. \
                                                        'Squat'.",
                                                },
                                                "target": {
                                                    "type": "string",
                                                    "description": "For sets or a time, \
                                                        only that: '5×5 @ 80 kg, rest 3 min', \
                                                        '3 × 45 s', '20 min'.",
                                                },
                                            },
                                            "required": ["what"],
                                            "additionalProperties": false,
                                        },
                                    },
                                    "test": {
                                        "type": "boolean",
                                        "description": "True for a test of where things stand \
                                            rather than practice.",
                                    },
                                    "activity": {
                                        "type": "string",
                                        "description": "Optional workout activity that counts \
                                            as this session, e.g. running, walking, cycling, \
                                            strength_training, yoga.",
                                    },
                                },
                                "required": ["title", "date"],
                                "additionalProperties": false,
                            },
                        })
                    ),
                    ("planned_through", day("How far ahead the plan now reaches, inclusive.")),
                    (
                        "replace",
                        flag(
                            "First delete this goal's open, unpinned, future plan sessions \
                             between the first session's day and planned_through."
                        )
                    ),
                ],
                &["goal", "sessions", "planned_through"]
            ),
            "Write the next sessions of a goal's plan as session tasks. Refuses dates past the \
             goal's horizon, and never deletes or edits pinned sessions or ones the person \
             wrote. With replace it first removes the unpinned, open, future sessions the plan \
             wrote over the same span. Direct in a dream when the goal's attention is nudge or \
             push; each session counts as one direct schedule move. Read goal_progress first \
             and keep sessions inside the plan's guardrails. They can go through a session step \
             by step in the Sessions pane: tell them that rather than reciting its sets.",
            run_plan_sessions
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "review_goal",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "forecast",
                        one_of("Will they make it, honestly, against the time left.", FORECASTS)
                    ),
                    ("summary", text("What the week showed against the plan, with the numbers.")),
                    ("next", text("What changes next week, if anything.")),
                ],
                &["goal", "forecast", "summary"]
            ),
            "Add this week's review to a goal: an honest forecast (on track, at risk or off \
             track), what happened with the numbers, and what changes. For a dated goal \
             forecast the date; for an ongoing one say the trend. Put any strategy change in \
             `next` as a proposal for the person -- never apply it yourself. A second review \
             on the same day replaces the first. Read goal_progress first. Direct in the \
             weekly review.",
            run_review_goal
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "start_experiment",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "question",
                        text("The question to answer, e.g. 'does magnesium improve my sleep?'.")
                    ),
                    (
                        "measures",
                        list(
                            "Trackers that answer it, by id or exact name. Leave out for the \
                             goal's own target metrics."
                        )
                    ),
                    (
                        "deciding",
                        text(
                            "The one of `measures` that decides the verdict, by id or exact \
                             name. Optional: the first decides when none is named."
                        )
                    ),
                    (
                        "exposure",
                        json!({
                            "type": "object",
                            "description": "How to tell the change was actually made. Optional.",
                            "properties": {
                                "kind": {
                                    "type": "string",
                                    "enum": ["tracker", "medication", "sessions"],
                                    "description": "Days a tracker has a value, medication \
                                        doses taken, or the goal's sessions done.",
                                },
                                "tracker": {
                                    "type": "string",
                                    "description": "For kind tracker: the tracker's id or \
                                        exact name.",
                                },
                                "medication": {
                                    "type": "string",
                                    "description": "For kind medication: the medication's id \
                                        or exact name.",
                                },
                            },
                            "required": ["kind"],
                            "additionalProperties": false,
                        })
                    ),
                    (
                        "baseline",
                        json!({
                            "type": "object",
                            "description": "What to compare the trial with.",
                            "properties": {
                                "kind": {
                                    "type": "string",
                                    "enum": ["window", "collect"],
                                    "description": "window (already recorded days) or collect \
                                        (days to record before the change begins).",
                                },
                                "from": {
                                    "type": "string",
                                    "description": "For window: first day, YYYY-MM-DD.",
                                },
                                "to": {
                                    "type": "string",
                                    "description": "For window: last day, YYYY-MM-DD.",
                                },
                                "days": {
                                    "type": "integer",
                                    "description": "For collect: how many days of baseline \
                                        to record first.",
                                },
                            },
                            "required": ["kind"],
                            "additionalProperties": false,
                        })
                    ),
                    ("check_by", day("The day by which the trial should be judged.")),
                    (
                        "changes",
                        json!({
                            "type": "array",
                            "description": "What the experiment changes, by pointer. Leave \
                                empty for one yet to begin.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "kind": {
                                        "type": "string",
                                        "enum": ["planVersion", "medication", "task"],
                                        "description": "The kind of change: a plan version that \
                                            ended, a medication, or a repeating task.",
                                    },
                                    "on": {
                                        "type": "string",
                                        "description": "For planVersion: the day it ended, \
                                            YYYY-MM-DD.",
                                    },
                                    "id": {
                                        "type": "string",
                                        "description": "For medication or task: its id or exact \
                                            name.",
                                    },
                                },
                                "required": ["kind"],
                                "additionalProperties": false,
                            },
                        })
                    ),
                ],
                &["goal", "question", "baseline", "check_by"]
            ),
            "Start an experiment under a goal: a question, what it measures, what changes and \
             what to compare it with. The change itself lives in one place -- the plan, a \
             medication or a repeating task -- and the experiment only links to it. Where the \
             deciding measure is taken from meetings, it needs meetings on 10 different days \
             before the change: make the baseline about three weeks, collected or recorded. Only in a conversation with them: starting one is a change \
             to strategy.",
            run_start_experiment
        )
    },
    Tool {
        hears: Some(Hears::Saved),
        ..tool!(
            "experiment_numbers",
            Read,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "experiment",
                        text("The experiment's id, from start_experiment or goal_progress.")
                    ),
                ],
                &["experiment"]
            ),
            "The before and during numbers of an experiment, computed in code: the dates, each \
             measure's mean, spread, change and effect, how much of the change was actually \
             made, anything else that changed in the window and why the numbers could be \
             inconclusive. Read it before drafting or concluding a verdict; never work these \
             numbers out yourself.",
            run_experiment_numbers
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "conclude_experiment",
            Write,
            Purpose,
            schema(
                vec![
                    ("goal", text(GOAL_ARG)),
                    (
                        "experiment",
                        text("The experiment's id, from start_experiment or goal_progress.")
                    ),
                    ("outcome", one_of("What the numbers say.", OUTCOMES)),
                    (
                        "text",
                        text(
                            "The verdict in a few sentences, with the numbers from \
                             experiment_numbers. At most 1,500 characters."
                        )
                    ),
                ],
                &["experiment", "outcome", "text"]
            ),
            "Write the verdict on an experiment from experiment_numbers and mark it concluded: \
             helped, did not, or inconclusive. The person's keep or drop decision is theirs \
             alone and is never set here. Direct in a dream.",
            run_conclude_experiment
        )
    },
];

// ---- finding what is named ---------------------------------------------

/// The goal an argument names: its id, or its title spelled any way in case.
/// A title that fits two goals is refused with both named.
pub(super) fn find_goal(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Goal> {
    find_goal_named(ctx, args, args.str("goal")?)
}

pub(super) fn find_goal_named(ctx: &ToolContext<'_>, args: &Args<'_>, raw: &str) -> Result<Goal> {
    let raw = raw.trim();
    if let Ok(id) = raw.parse::<GoalId>() {
        return ctx.vault.goal(id);
    }
    let wanted = raw.to_lowercase();
    let mut found: Vec<Goal> = ctx
        .vault
        .goals(&GoalQuery::default())?
        .into_iter()
        .filter(|g| g.title.trim().to_lowercase() == wanted)
        .collect();
    match found.len() {
        0 => Err(args.bad(format!(
            "no goal is called {raw:?}. list_goals names them; pass its id or its exact title"
        ))),
        1 => Ok(found.remove(0)),
        _ => Err(args.bad(format!(
            "{} goals are called {raw:?}: {}. Pass the id of the one meant.",
            found.len(),
            found
                .iter()
                .map(|g| format!("{} ({})", g.id, g.status.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// In a run nobody is watching -- a dream, a daytime run -- the assistant
/// acts on a goal by itself only when the goal is open and its dial is
/// Nudge or Push. Quiet counts and nothing more; a goal done or dropped is
/// left alone. In a conversation the person is there to say.
fn refuse_unwatched_on_quiet(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    goal: &Goal,
    what: &str,
) -> Result<()> {
    if ctx.drafting.is_none() && !ctx.unattended {
        return Ok(());
    }
    if !goal.status.is_open() {
        return Err(args.bad(format!(
            "\u{201c}{}\u{201d} is {}, so the assistant does not {what} on its own",
            goal.title,
            goal.status.as_str()
        )));
    }
    if goal.attention.is_quiet() {
        return Err(args.bad(format!(
            "\u{201c}{}\u{201d} has the attention dial on Quiet, so the assistant does not \
             {what} on its own. Ask them, or leave it.",
            goal.title
        )));
    }
    Ok(())
}

/// A tool that only a conversation may use: a run nobody is watching, a
/// job's follow-up or an MCP client is refused before it reads anything.
pub(super) fn refuse_chat_only(ctx: &ToolContext<'_>, args: &Args<'_>, what: &str) -> Result<()> {
    if ctx.unattended
        || ctx.drafting.is_some()
        || ctx.follow_up
        || matches!(ctx.caller, Some(super::Caller::Mcp { .. }))
    {
        return Err(args.bad(format!(
            "{what} is theirs to say, in a conversation with them. A run nobody is watching \
             cannot do it: ask them in your next message."
        )));
    }
    Ok(())
}

fn skill_from(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Option<SkillId>> {
    let Some(raw) = args.opt_str("skill").map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let skills = ctx.vault.skills()?;
    let wanted = raw.to_lowercase();
    skills
        .iter()
        .find(|s| s.id.to_string() == raw || s.name.trim().to_lowercase() == wanted)
        .map(|s| Some(s.id))
        .ok_or_else(|| {
            args.bad(format!(
                "no skill is called {raw:?}; they are: {}",
                skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
            ))
        })
}

fn forecast_from(args: &Args<'_>) -> Result<Forecast> {
    let raw = args.str("forecast")?;
    match raw.trim().to_lowercase().replace([' ', '-', '_'], "").as_str() {
        "ontrack" => Ok(Forecast::OnTrack),
        "atrisk" => Ok(Forecast::AtRisk),
        "offtrack" => Ok(Forecast::OffTrack),
        _ => {
            Err(args.bad(format!("`forecast` must be on track, at risk or off track, not {raw:?}")))
        }
    }
}

fn forecast_word(forecast: Forecast) -> &'static str {
    match forecast {
        Forecast::OnTrack => "on track",
        Forecast::AtRisk => "at risk",
        Forecast::OffTrack => "off track",
    }
}

// ---- attention and the plan ------------------------------------------------

fn run_set_attention(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_chat_only(ctx, args, "changing how much attention a goal gets")?;
    let before = find_goal(ctx, args)?;
    let raw = args.str("attention")?;
    let attention = Attention::parse(raw).ok_or_else(|| {
        args.bad(format!("`attention` must be quiet, nudge or push, not {raw:?}"))
    })?;
    let goal = ctx.vault.set_attention(before.id, attention)?;
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!("Set \u{201c}{}\u{201d} attention to {}", goal.title, attention.as_str()),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": "changed attention",
        "kind": "goal",
        "name": goal.title,
        "id": goal.id.to_string(),
        "attention": goal.attention.as_str(),
    }))
}

fn checked_text(args: &Args<'_>, key: &str, max: usize, label: &str) -> Result<Option<String>> {
    let Some(raw) = args.opt_str(key) else { return Ok(None) };
    let text = raw.trim();
    let chars = text.chars().count();
    if chars > max {
        return Err(args.bad(format!(
            "{label} is at most {max} characters; this one is {chars}. Say it shorter."
        )));
    }
    Ok(Some(text.to_string()))
}

fn run_write_plan(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_chat_only(ctx, args, "writing a goal's plan")?;
    let before = find_goal(ctx, args)?;
    let prose = checked_text(args, "prose", MAX_PLAN_CHARS, "the plan prose")?;
    let guardrails =
        checked_text(args, "guardrails", MAX_GUARDRAILS_CHARS, "the plan's guardrails")?;
    let skill = skill_from(ctx, args)?;
    if prose.is_none() && guardrails.is_none() && skill.is_none() {
        return Err(args.bad("give `prose`, `guardrails`, `skill` or any combination"));
    }
    let reason = args.str("reason")?.trim();
    if reason.is_empty() {
        return Err(args.bad("`reason` is what changed and why; it cannot be empty"));
    }
    let edit = PlanEdit { prose, guardrails, skill_id: skill, reason: reason.to_string() };
    let had_plan = before.plan.is_some();
    let goal = ctx.vault.write_plan(before.id, edit, ctx.today)?;
    let action = if had_plan { "updated the plan" } else { "wrote the plan" };
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!(
            "{} for \u{201c}{}\u{201d}",
            if had_plan { "Updated the plan" } else { "Wrote the plan" },
            goal.title
        ),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": action,
        "kind": "goal",
        "name": goal.title,
        "id": goal.id.to_string(),
        "attention": goal.attention.as_str(),
        "has_plan": goal.plan.is_some(),
    }))
}

fn facts_from_args(args: &Args<'_>) -> Result<Vec<FactEdit>> {
    let Some(raw) = args.value.get("facts").filter(|v| !v.is_null()) else {
        return Err(args.bad("`facts` is required: a list of {key, value} objects"));
    };
    let Some(rows) = raw.as_array() else {
        return Err(args.bad("`facts` must be a list of {key, value} objects"));
    };
    if rows.is_empty() {
        return Err(args.bad("`facts` needs at least one fact to set or remove"));
    }
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let Some(map) = row.as_object() else {
            return Err(
                args.bad(format!("`facts[{i}]` must be an object like {{\"key\": \"Squat\"}}"))
            );
        };
        let key = map
            .get("key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| args.bad(format!("`facts[{i}].key` is required")))?;
        if key.chars().count() > MAX_FACT_KEY_CHARS {
            return Err(
                args.bad(format!("`facts[{i}].key` is at most {MAX_FACT_KEY_CHARS} characters"))
            );
        }
        let value = match map.get("value") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => {
                let s = s.trim();
                if s.is_empty() {
                    None
                } else if s.chars().count() > MAX_FACT_VALUE_CHARS {
                    return Err(args.bad(format!(
                        "`facts[{i}].value` is at most {MAX_FACT_VALUE_CHARS} characters"
                    )));
                } else {
                    Some(s.to_string())
                }
            }
            Some(_) => {
                return Err(args.bad(format!("`facts[{i}].value` must be a string or null")));
            }
        };
        out.push(FactEdit { key: key.to_string(), value });
    }
    Ok(out)
}

fn run_set_plan_facts(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let before = find_goal(ctx, args)?;
    refuse_unwatched_on_quiet(ctx, args, &before, "keep its plan's facts")?;
    let facts = facts_from_args(args)?;
    let reason = args.str("reason")?.trim();
    if reason.is_empty() {
        return Err(args.bad("`reason` is why the facts changed; it cannot be empty"));
    }
    let goal = ctx.vault.set_plan_facts(before.id, facts, reason, ctx.today)?;
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!("Updated the plan facts for \u{201c}{}\u{201d}", goal.title),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    let facts: Vec<Value> = goal
        .plan
        .as_ref()
        .map(|p| {
            p.facts
                .iter()
                .map(|f| json!({ "key": f.key, "value": f.value, "on": f.on.to_string() }))
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "ok": true,
        "action": "updated plan facts",
        "kind": "goal",
        "name": goal.title,
        "id": goal.id.to_string(),
        "facts": facts,
    }))
}

// ---- parsing dates, times and sessions -------------------------------------

fn parse_u32_value(args: &Args<'_>, label: &str, value: &Value) -> Result<u32> {
    let parsed = value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|n| u64::try_from(n).ok()))
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .ok_or_else(|| args.bad(format!("`{label}` must be a whole number")))?;
    u32::try_from(parsed)
        .map_err(|_| args.bad(format!("`{label}` is too large; the most is {}", u32::MAX)))
}

fn parse_date_value(args: &Args<'_>, label: &str, value: &Value) -> Result<Date> {
    let raw = value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| args.bad(format!("`{label}` must be a date like 2026-09-14")))?;
    raw.parse::<Date>()
        .map_err(|_| args.bad(format!("`{label}` must be a date like 2026-09-14, got {raw:?}")))
}

fn parse_time_value(args: &Args<'_>, label: &str, value: &Value) -> Result<Time> {
    let raw = value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| args.bad(format!("`{label}` must be a time like 09:30")))?;
    raw.parse::<Time>()
        .or_else(|_| format!("{raw}:00").parse::<Time>())
        .map_err(|_| args.bad(format!("`{label}` must be a time like 09:30, got {raw:?}")))
}

fn activity_from_value(args: &Args<'_>, label: &str, value: &Value) -> Result<Option<Activity>> {
    if value.is_null() {
        return Ok(None);
    }
    let raw = value
        .as_str()
        .map(str::trim)
        .ok_or_else(|| args.bad(format!("`{label}` must be an activity name")))?;
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let key = raw.to_lowercase().replace([' ', '-'], "_");
    serde_json::from_value::<Activity>(json!(key)).map(Some).map_err(|_| {
        args.bad(format!(
            "`{label}` is not a known activity: {raw:?}; try running, walking, cycling, \
             swimming, hiking, rowing, strength_training, yoga, pilates, flexibility, hiit, \
             dance, tennis, soccer, basketball or golf"
        ))
    })
}

fn items_from_value(args: &Args<'_>, label: &str, value: &Value) -> Result<Vec<SessionItem>> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    let rows = value
        .as_array()
        .ok_or_else(|| args.bad(format!("`{label}` must be a list of {{what, target}} objects")))?;
    let mut items = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let Some(map) = row.as_object() else {
            return Err(
                args.bad(format!("`{label}[{i}]` must be an object like {{\"what\": \"Squat\"}}"))
            );
        };
        let what = map
            .get("what")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| args.bad(format!("`{label}[{i}].what` is required")))?;
        let target = map
            .get("target")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        items.push(SessionItem { what: what.to_string(), target });
    }
    Ok(items)
}

fn planned_sessions_from_args(args: &Args<'_>) -> Result<Vec<PlannedSession>> {
    let Some(raw) = args.value.get("sessions").filter(|v| !v.is_null()) else {
        return Err(args.bad("`sessions` is required: a list of sessions to write"));
    };
    let Some(rows) = raw.as_array() else {
        return Err(args.bad("`sessions` must be a list of sessions"));
    };
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let Some(map) = row.as_object() else {
            return Err(args.bad(format!(
                "`sessions[{i}]` must be an object like {{\"title\": \"...\", \"date\": \"...\"}}"
            )));
        };
        let label = format!("sessions[{i}]");
        let title = map
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| args.bad(format!("`{label}.title` is required")))?;
        let date_value = map
            .get("date")
            .filter(|v| !v.is_null())
            .ok_or_else(|| args.bad(format!("`{label}.date` is required")))?;
        let date = parse_date_value(args, &format!("{label}.date"), date_value)?;
        let time = match map.get("time") {
            None | Some(Value::Null) => None,
            Some(v) => Some(parse_time_value(args, &format!("{label}.time"), v)?),
        };
        let minutes = match map.get("minutes") {
            None | Some(Value::Null) => None,
            Some(v) => Some(parse_u32_value(args, &format!("{label}.minutes"), v)?),
        };
        let items = match map.get("items") {
            None | Some(Value::Null) => Vec::new(),
            Some(v) => items_from_value(args, &format!("{label}.items"), v)?,
        };
        let test = match map.get("test") {
            None | Some(Value::Null) => false,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| args.bad(format!("`{label}.test` must be true or false")))?,
        };
        let activity = match map.get("activity") {
            None | Some(Value::Null) => None,
            Some(v) => activity_from_value(args, &format!("{label}.activity"), v)?,
        };
        out.push(PlannedSession {
            title: title.to_string(),
            date,
            time,
            minutes,
            items,
            test,
            activity,
        });
    }
    Ok(out)
}

fn run_plan_sessions(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let before = find_goal(ctx, args)?;
    let sessions = planned_sessions_from_args(args)?;
    let planned_through = args.date("planned_through")?;
    let replace = args.bool_or("replace", false);
    if ctx.drafting.is_some() || ctx.unattended {
        if before.attention.is_quiet() {
            return Err(args.bad(format!(
                "\u{201c}{}\u{201d} has the attention dial on Quiet, so the assistant does not \
                 write sessions for it on its own. Ask them, or set_attention in a \
                 conversation.",
                before.title
            )));
        }
        if ctx.drafting.is_some() {
            let Some(remaining) = super::tasks::direct_moves_remaining(ctx) else {
                return Err(args.bad(
                    "this run has no id to count its schedule changes against, so it cannot \
                     plan sessions directly",
                ));
            };
            if sessions.len() > remaining {
                return Err(args.bad(format!(
                    "planning {} sessions would make more than {} direct schedule changes in \
                     one run ({remaining} left). Plan fewer, or leave them for the person.",
                    sessions.len(),
                    super::tasks::MAX_DIRECT_MOVES
                )));
            }
        }
    }
    let plan = SessionPlan { sessions, planned_through, replace };
    let result = ctx.vault.plan_sessions(before.id, plan, ctx.today)?;
    let after = ctx.vault.goal(before.id)?;
    // The sessions it replaced, as they were, so undoing the run brings them
    // back rather than leaving the week empty.
    for task in &result.removed {
        let when =
            task.due_date.map(|d| format!(" on {}", super::tasks::long_day(d))).unwrap_or_default();
        log_change(
            ctx,
            args,
            ChangeArea::Schedule,
            format!("Replaced \u{201c}{}\u{201d}{when}", task.title),
            vec![Before::Task(Box::new(task.clone()))],
            vec![],
        )?;
    }
    for task in &result.written {
        let when =
            task.due_date.map(|d| format!(" on {}", super::tasks::long_day(d))).unwrap_or_default();
        log_change(
            ctx,
            args,
            ChangeArea::Schedule,
            format!("Planned \u{201c}{}\u{201d}{when}", task.title),
            vec![],
            vec![RecordRef::Task(task.id)],
        )?;
    }
    if before.plan != after.plan {
        log_change(
            ctx,
            args,
            ChangeArea::Goal,
            format!("Updated the plan for \u{201c}{}\u{201d}", before.title),
            vec![Before::Goal(Box::new(before.clone()))],
            vec![],
        )?;
    }
    let written: Vec<Value> = result
        .written
        .iter()
        .map(|t| {
            json!({
                "id": t.id.to_string(),
                "title": t.title,
                "date": t.due_date.map(|d| d.to_string()),
            })
        })
        .collect();
    Ok(json!({
        "ok": true,
        "action": "planned sessions",
        "kind": "goal",
        "name": after.title,
        "id": after.id.to_string(),
        "written": written,
        "removed": result.removed.len(),
        "planned_through": after
            .plan
            .as_ref()
            .and_then(|p| p.planned_through)
            .map(|d| d.to_string())
            .unwrap_or_else(|| planned_through.to_string()),
    }))
}

fn run_review_goal(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let before = find_goal(ctx, args)?;
    refuse_unwatched_on_quiet(ctx, args, &before, "review it")?;
    let forecast = forecast_from(args)?;
    let summary = args.str("summary")?.trim();
    let next = args.opt_str("next").unwrap_or_default().trim();
    if summary.is_empty() {
        return Err(args.bad("`summary` is what the week showed, with the numbers"));
    }
    if summary.chars().count() > MAX_REVIEW_CHARS || next.chars().count() > MAX_REVIEW_CHARS {
        return Err(args.bad(format!(
            "the summary and the next step are at most {MAX_REVIEW_CHARS} characters each"
        )));
    }
    let review = GoalReview {
        on: ctx.today,
        forecast,
        summary: summary.to_string(),
        next: next.to_string(),
    };
    let goal = ctx.vault.add_goal_review(before.id, review)?;
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!("Reviewed \u{201c}{}\u{201d}: {}", goal.title, forecast_word(forecast)),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": "reviewed",
        "kind": "goal",
        "name": goal.title,
        "id": goal.id.to_string(),
        "forecast": forecast_word(forecast),
        "reviews": goal.reviews.len(),
    }))
}

// ---- experiments -----------------------------------------------------------

fn experiment_status_word(status: ExperimentStatus) -> &'static str {
    match status {
        ExperimentStatus::Collecting => "collecting",
        ExperimentStatus::Running => "running",
        ExperimentStatus::Concluded => "concluded",
        ExperimentStatus::Abandoned => "abandoned",
    }
}

fn outcome_word(outcome: ExperimentOutcome) -> &'static str {
    match outcome {
        ExperimentOutcome::Helped => "helped",
        ExperimentOutcome::DidNot => "did_not",
        ExperimentOutcome::Inconclusive => "inconclusive",
    }
}

fn resolve_medication(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    label: &str,
    raw: &str,
) -> Result<MedicationId> {
    // Before anything is looked up: a refusal below names the medications.
    if !access(ctx).reads(super::Domain::Health) {
        return Err(args.bad("this connection may not see Health, so it cannot name a medication"));
    }
    let raw = raw.trim();
    if let Ok(id) = raw.parse::<MedicationId>() {
        return Ok(id);
    }
    let wanted = raw.to_lowercase();
    let meds = ctx.vault.list_medications()?;
    let mut found: Vec<MedicationId> =
        meds.iter().filter(|m| m.name.trim().to_lowercase() == wanted).map(|m| m.id).collect();
    match found.len() {
        0 => Err(args.bad(format!(
            "no medication is called {raw:?} and it is not an id; name one of: {}",
            meds.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")
        ))),
        1 => Ok(found.remove(0)),
        _ => Err(args
            .bad(format!("more than one medication is called {raw:?}; pass its id in `{label}`"))),
    }
}

fn measures_from_args(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Vec<TrackerId>> {
    let mut out = Vec::new();
    for raw in args.strings("measures") {
        let tracker = super::trackers::lookup_tracker(ctx, args, &raw)?;
        if !out.contains(&tracker.id) {
            out.push(tracker.id);
        }
    }
    Ok(out)
}

fn exposure_from_value(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    label: &str,
    value: Option<&Value>,
) -> Result<Option<Exposure>> {
    let Some(value) = value.filter(|v| !v.is_null()) else { return Ok(None) };
    match value {
        Value::String(s) if s.trim().eq_ignore_ascii_case("sessions") => {
            Ok(Some(Exposure::Sessions))
        }
        Value::String(other) => Err(args.bad(format!(
            "`{label}` must be an object like {{\"kind\": \"sessions\"}}, not {other:?}"
        ))),
        Value::Object(map) => {
            let kind = map
                .get("kind")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_default();
            match kind.as_str() {
                "sessions" => Ok(Some(Exposure::Sessions)),
                "tracker" => {
                    let raw = map
                        .get("tracker")
                        .or_else(|| map.get("id"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            args.bad(format!("`{label}.tracker` is required for kind tracker"))
                        })?;
                    let tracker = super::trackers::lookup_tracker(ctx, args, raw)?;
                    Ok(Some(Exposure::Tracker { id: tracker.id }))
                }
                "medication" => {
                    let raw = map
                        .get("medication")
                        .or_else(|| map.get("id"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            args.bad(format!(
                                "`{label}.medication` is required for kind medication"
                            ))
                        })?;
                    Ok(Some(Exposure::Medication {
                        id: resolve_medication(ctx, args, &format!("{label}.medication"), raw)?,
                    }))
                }
                other => Err(args.bad(format!(
                    "`{label}.kind` must be tracker, medication or sessions, not {other:?}"
                ))),
            }
        }
        _ => Err(args.bad(format!("`{label}` must be an object like {{\"kind\": \"sessions\"}}"))),
    }
}

fn baseline_from_args(args: &Args<'_>) -> Result<Baseline> {
    let raw =
        args.value.get("baseline").filter(|v| !v.is_null()).ok_or_else(|| {
            args.bad("`baseline` is required: {kind: \"window\"|\"collect\", ...}")
        })?;
    let map = raw.as_object().ok_or_else(|| {
        args.bad("`baseline` must be an object like {\"kind\": \"collect\", \"days\": 14}")
    })?;
    let kind = map
        .get("kind")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    match kind.as_str() {
        "window" => {
            let from_v = map
                .get("from")
                .filter(|v| !v.is_null())
                .ok_or_else(|| args.bad("`baseline.from` is required for a window"))?;
            let to_v = map
                .get("to")
                .filter(|v| !v.is_null())
                .ok_or_else(|| args.bad("`baseline.to` is required for a window"))?;
            let from = parse_date_value(args, "baseline.from", from_v)?;
            let to = parse_date_value(args, "baseline.to", to_v)?;
            if to < from {
                return Err(args.bad("`baseline.to` is before `baseline.from`"));
            }
            Ok(Baseline::Window { from, to })
        }
        "collect" => {
            let days_v = map
                .get("days")
                .filter(|v| !v.is_null())
                .ok_or_else(|| args.bad("`baseline.days` is required for collect"))?;
            let days = parse_u32_value(args, "baseline.days", days_v)?;
            if days == 0 {
                return Err(args.bad("`baseline.days` must be at least 1"));
            }
            Ok(Baseline::Collect { days })
        }
        other => Err(args.bad(format!("`baseline.kind` must be window or collect, not {other:?}"))),
    }
}

fn changes_from_args(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Vec<ExperimentChange>> {
    let Some(raw) = args.value.get("changes").filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let rows = raw
        .as_array()
        .ok_or_else(|| args.bad("`changes` must be a list of {kind, ...} objects"))?;
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let label = format!("changes[{i}]");
        let Some(map) = row.as_object() else {
            return Err(args.bad(format!("`{label}` must be an object")));
        };
        let kind = map
            .get("kind")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_lowercase().replace(['_', '-', ' '], ""))
            .unwrap_or_default();
        match kind.as_str() {
            "planversion" => {
                let on_v = map
                    .get("on")
                    .filter(|v| !v.is_null())
                    .ok_or_else(|| args.bad(format!("`{label}.on` is required for planVersion")))?;
                let on = parse_date_value(args, &format!("{label}.on"), on_v)?;
                out.push(ExperimentChange::PlanVersion { on });
            }
            "medication" => {
                let raw = map
                    .get("id")
                    .or_else(|| map.get("medication"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        args.bad(format!("`{label}.id` is required for a medication change"))
                    })?;
                out.push(ExperimentChange::Medication {
                    id: resolve_medication(ctx, args, &format!("{label}.id"), raw)?,
                });
            }
            "task" => {
                let raw = map
                    .get("id")
                    .or_else(|| map.get("task"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        args.bad(format!("`{label}.id` is required for a task change"))
                    })?;
                let id = raw.parse::<TaskId>().map_err(|_| {
                    args.bad(format!("`{label}.id` must be a task id, got {raw:?}"))
                })?;
                if ctx.vault.supports_tasks() {
                    ctx.vault.task(id).map_err(|_| {
                        Error::Invalid(format!(
                            "no task with id {id}. Call list_tasks and use an id from it."
                        ))
                    })?;
                }
                out.push(ExperimentChange::Task { id });
            }
            other => {
                return Err(args.bad(format!(
                    "`{label}.kind` must be planVersion, medication or task, not {other:?}"
                )));
            }
        }
    }
    Ok(out)
}

fn experiment_draft_from_args(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<ExperimentDraft> {
    let question = args.str("question")?.trim();
    if question.is_empty() {
        return Err(args.bad("`question` cannot be empty"));
    }
    let chars = question.chars().count();
    if chars > MAX_QUESTION_CHARS {
        return Err(args.bad(format!(
            "`question` is at most {MAX_QUESTION_CHARS} characters; this one is {chars}"
        )));
    }
    let deciding = match args.opt_str("deciding").map(str::trim).filter(|d| !d.is_empty()) {
        Some(raw) => Some(super::trackers::lookup_tracker(ctx, args, raw)?.id),
        None => None,
    };
    Ok(ExperimentDraft {
        deciding,
        question: question.to_string(),
        measures: measures_from_args(ctx, args)?,
        exposure: exposure_from_value(ctx, args, "exposure", args.value.get("exposure"))?,
        baseline: baseline_from_args(args)?,
        check_by: args.date("check_by")?,
        changes: changes_from_args(ctx, args)?,
    })
}

fn run_start_experiment(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_chat_only(ctx, args, "starting an experiment")?;
    let goal = find_goal(ctx, args)?;
    let draft = experiment_draft_from_args(ctx, args)?;
    let experiment = ctx.vault.start_experiment(goal.id, draft, ctx.today)?;
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!(
            "Started the experiment \u{201c}{}\u{201d} on \u{201c}{}\u{201d}",
            experiment.question, goal.title
        ),
        vec![Before::Goal(Box::new(goal.clone()))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": "started experiment",
        "kind": "experiment",
        "name": experiment.question,
        "id": experiment.id,
        "goal_id": goal.id.to_string(),
        "status": experiment_status_word(experiment.status),
        "check_by": experiment.check_by.to_string(),
    }))
}

fn resolve_experiment(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<(Goal, String)> {
    let id = args.str("experiment")?.trim().to_string();
    if id.is_empty() {
        return Err(args.bad("`experiment` cannot be empty"));
    }
    if let Some(raw) = args.opt_str("goal") {
        let goal = find_goal_named(ctx, args, raw)?;
        if !goal.experiments.iter().any(|e| e.id == id) {
            return Err(args.bad(format!(
                "\u{201c}{}\u{201d} has no experiment with id {id:?}; its experiments are: {}",
                goal.title,
                if goal.experiments.is_empty() {
                    "none".to_string()
                } else {
                    goal.experiments.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join(", ")
                }
            )));
        }
        return Ok((goal, id));
    }
    let mut rows =
        ctx.vault.experiments()?.into_iter().filter(|r| r.experiment.id == id).collect::<Vec<_>>();
    match rows.len() {
        0 => Err(args.bad(format!(
            "no experiment has id {id:?}. goal_progress lists a goal's experiments; pass `goal` \
             as well to say which"
        ))),
        1 => {
            let row = rows.remove(0);
            let goal = ctx.vault.goal(row.goal_id)?;
            Ok((goal, id))
        }
        _ => Err(args.bad(format!(
            "more than one goal has an experiment with id {id:?}; pass `goal` to say which"
        ))),
    }
}

fn run_experiment_numbers(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (goal, id) = resolve_experiment(ctx, args)?;
    let mut numbers = ctx.vault.experiment_numbers(&access(ctx), goal.id, &id, ctx.today)?;
    if ctx.hides_assistants_writing() {
        numbers.other_changes.clear();
    }
    // The read model serialises in the interface's camelCase; every key the
    // model reads from a tool is snake_case, so the numbers are too.
    let mut out = snake_keys(serde_json::to_value(&numbers)?);
    count_points(&mut out);
    if let Some(map) = out.as_object_mut() {
        map.insert("goal_id".into(), json!(goal.id.to_string()));
        map.insert("goal_title".into(), json!(goal.title));
    }
    Ok(out)
}

/// Every event's point, with when and on what, is for the interface to draw.
/// The model is told how many there are on each side: the medians and what they
/// amount to are already beside them.
fn count_points(numbers: &mut Value) {
    let Some(measures) = numbers.get_mut("measures").and_then(Value::as_array_mut) else {
        return;
    };
    for measure in measures {
        for side in ["before", "during"] {
            let side = measure.get_mut("events").and_then(|events| events.get_mut(side));
            if let Some(side) = side.and_then(Value::as_object_mut) {
                let count = side.remove("points").and_then(|p| p.as_array().map(Vec::len));
                side.insert("count".into(), json!(count.unwrap_or(0)));
            }
        }
    }
}

/// `value` with every object key turned from camelCase into snake_case, all
/// the way down. Values are left alone.
fn snake_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| {
                    let mut snake = String::with_capacity(key.len() + 4);
                    for c in key.chars() {
                        if c.is_ascii_uppercase() {
                            snake.push('_');
                            snake.push(c.to_ascii_lowercase());
                        } else {
                            snake.push(c);
                        }
                    }
                    (snake, snake_keys(value))
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(snake_keys).collect()),
        other => other,
    }
}

fn outcome_from_args(args: &Args<'_>) -> Result<ExperimentOutcome> {
    let raw = args.str("outcome")?;
    match raw.trim().to_lowercase().replace([' ', '-', '_'], "").as_str() {
        "helped" | "help" => Ok(ExperimentOutcome::Helped),
        "didnot" | "didnt" | "no" => Ok(ExperimentOutcome::DidNot),
        "inconclusive" | "unclear" => Ok(ExperimentOutcome::Inconclusive),
        _ => {
            Err(args.bad(format!("`outcome` must be helped, did_not or inconclusive, not {raw:?}")))
        }
    }
}

fn run_conclude_experiment(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (before, id) = resolve_experiment(ctx, args)?;
    refuse_unwatched_on_quiet(ctx, args, &before, "settle its experiments")?;
    let outcome = outcome_from_args(args)?;
    let text = args.str("text")?.trim();
    if text.is_empty() {
        return Err(args.bad("`text` is the verdict in a few sentences; it cannot be empty"));
    }
    let chars = text.chars().count();
    if chars > MAX_VERDICT_CHARS {
        return Err(args.bad(format!(
            "the verdict is at most {MAX_VERDICT_CHARS} characters; this one is {chars}"
        )));
    }
    if outcome != ExperimentOutcome::Inconclusive {
        let numbers = ctx.vault.experiment_numbers(&access(ctx), before.id, &id, ctx.today)?;
        if let Some(reason) = numbers.inconclusive_because {
            return Err(args.bad(format!(
                "the numbers cannot support that verdict: {reason}. Conclude it as \
                 inconclusive instead."
            )));
        }
    }
    let question = before
        .experiments
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.question.clone())
        .unwrap_or_else(|| id.clone());
    let goal_id = before.id;
    let verdict = Verdict { outcome, text: text.to_string(), on: ctx.today };
    let change = ExperimentUpdate {
        status: Some(ExperimentStatus::Concluded),
        verdict: Some(verdict),
        decision: None,
        check_by: None,
        started: None,
    };
    let experiment = ctx.vault.update_experiment(goal_id, &id, change)?;
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!(
            "Concluded the experiment \u{201c}{question}\u{201d} on \u{201c}{}\u{201d}",
            before.title
        ),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": "concluded experiment",
        "kind": "experiment",
        "name": question,
        "id": experiment.id,
        "goal_id": goal_id.to_string(),
        "status": experiment_status_word(experiment.status),
        "outcome": outcome_word(outcome),
        "text": text,
    }))
}

// ---- goal_progress ---------------------------------------------------------

fn experiment_json(e: &Experiment) -> Value {
    let mut out = json!({
        "id": e.id,
        "question": e.question,
        "status": experiment_status_word(e.status),
        "check_by": e.check_by.to_string(),
    });
    let map = out.as_object_mut().expect("just built an object");
    if let Some(started) = e.started {
        map.insert("started".into(), json!(started.to_string()));
    }
    if let Some(v) = &e.verdict {
        map.insert(
            "verdict".into(),
            json!({ "outcome": outcome_word(v.outcome), "text": v.text, "on": v.on.to_string() }),
        );
    }
    if let Some(decision) = e.decision {
        map.insert(
            "decision".into(),
            json!(match decision {
                jatayu_core::plan::Decision::Keep => "keep",
                jatayu_core::plan::Decision::Drop => "drop",
            }),
        );
    }
    out
}

fn run_goal_progress(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let goal = find_goal(ctx, args)?;
    let progress = ctx.vault.goal_progress(&access(ctx), goal.id, ctx.today)?;
    let measures: Vec<Value> = progress
        .measures
        .iter()
        .map(|m| {
            let mut row =
                json!({ "tracker_id": m.tracker_id.to_string(), "name": m.name, "line": m.line });
            let o = row.as_object_mut().expect("an object");
            if let Some(s) = &m.standing {
                o.insert("standing".into(), json!(s));
            }
            if let Some(q) = &m.question {
                o.insert("check_in_question".into(), json!(q));
            }
            row
        })
        .collect();
    let reviews: Vec<Value> = goal
        .reviews
        .iter()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|r| {
            json!({ "on": r.on.to_string(), "forecast": forecast_word(r.forecast),
                    "summary": r.summary, "next": r.next })
        })
        .collect();
    let plan_prose = progress.plan.clone().or_else(|| goal.plan.as_ref().map(|p| p.prose.clone()));
    let mut out = json!({
        "goal_id": goal.id.to_string(),
        "title": goal.title,
        "status": goal.status.as_str(),
        "attention": goal.attention.as_str(),
        "horizon": goal.horizon.map(|h| h.to_string()),
        "weeks_left": progress.weeks_left,
        "measures": measures,
        "this_week": {
            "sessions_planned": progress.sessions_planned,
            "sessions_done": progress.sessions_done,
            "minutes_planned": progress.minutes_planned,
            "minutes_done": progress.minutes_done,
        },
        "open_tasks": progress.open_tasks,
        "tasks_done_this_week": progress.tasks_done_this_week,
    });
    let o = out.as_object_mut().expect("an object");
    if !goal.why.trim().is_empty() {
        o.insert("why".into(), json!(goal.why));
    }
    // The plan, its facts and the reviews are the assistant's own words,
    // which may rest on records this caller cannot read.
    if ctx.hides_assistants_writing() {
        let has_writing = plan_prose.as_ref().is_some_and(|p| !p.trim().is_empty())
            || !reviews.is_empty()
            || goal.plan.as_ref().is_some_and(|p| {
                !p.guardrails.trim().is_empty() || !p.facts.is_empty() || !p.versions.is_empty()
            })
            || !goal.experiments.is_empty();
        if has_writing {
            o.insert("withheld".into(), json!(ctx.withheld_note()));
        }
    } else {
        o.insert("reviews".into(), json!(reviews));
        if let Some(plan) = &goal.plan {
            o.insert("plan".into(), json!(plan.prose));
            if !plan.guardrails.trim().is_empty() {
                o.insert("guardrails".into(), json!(plan.guardrails));
            }
            if !plan.facts.is_empty() {
                let facts: Vec<Value> = plan
                    .facts
                    .iter()
                    .map(|f| json!({ "key": f.key, "value": f.value, "on": f.on.to_string() }))
                    .collect();
                o.insert("facts".into(), json!(facts));
            }
            if let Some(through) = plan.planned_through {
                o.insert("planned_through".into(), json!(through.to_string()));
            }
            if let Some(skill) = plan.skill_id {
                o.insert("skill_id".into(), json!(skill.to_string()));
            }
        } else if let Some(prose) = plan_prose {
            o.insert("plan".into(), json!(prose));
        } else if !goal.attention.is_quiet() {
            o.insert("plan".into(), json!("no plan yet"));
        }
        if !goal.experiments.is_empty() {
            o.insert(
                "experiments".into(),
                json!(goal.experiments.iter().map(experiment_json).collect::<Vec<_>>()),
            );
        }
    }
    Ok(out)
}
