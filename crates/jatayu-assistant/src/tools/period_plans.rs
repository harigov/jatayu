//! Planning a week, a month, a quarter or a year with the person: reading and
//! writing the plan they are making together, and the numbers it has to fit.
//! See [`jatayu_core::period_plan`] and the `planning` skill, which says how such a
//! conversation goes.
//!
//! The plan is a page in the journal of plans, so a conversation links to it
//! rather than reciting it. A draft steers nothing. An agreed one is read by
//! every run that works unasked, which is why agreeing, and changing what was
//! agreed, count as [`Keeps`] -- asked about once a stranger's words are in
//! the conversation, and never open to an MCP client.

use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::journals::{DRAFT_NOTE, unasked};
use super::{
    Args, Domain, Hears, Keeps, Tool, ToolContext, access, day, limit_arg, load_by_id, one_of,
    schema, text,
};
use jatayu_core::error::{Error, Result};
use jatayu_core::id::EntryId;
use jatayu_core::model::{Entry, EntrySummary};
use jatayu_core::period_plan::EntryPlan;
use jatayu_core::tracker::{Period, Tracker};
use jatayu_core::vault::PeriodPlanText;

const PERIODS: [&str; 5] = ["day", "week", "month", "quarter", "year"];

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::OriginMarked),
        ..tool!(
            "read_period_plans",
            Read,
            Journals,
            schema(
                vec![
                    ("period", one_of("Only plans for this kind of period.", &PERIODS)),
                    (
                        "date",
                        day(
                            "Any day in the period wanted. With `period`, answers that one plan in \
                             full."
                        )
                    ),
                    ("from", day("List plans for periods from this day on.")),
                    ("to", day("List plans for periods up to this day.")),
                    limit_arg(),
                ],
                &[]
            ),
            "The plans you and they have written for a week, a month, a quarter or a year, kept \
             as pages in the Plans journal. With no arguments: every plan in force on `date` \
             (today by default), in full. With `period` and `date`: that one, such as last \
             week's. With `from` or `to`: a list to look back over, without the text. Each says \
             whether it is a draft, agreed or reviewed, and gives a `link` to show them and the \
             `version` a change to it needs. Not a goal's own plan, which list_goals and \
             goal_progress show.",
            run_read
        )
    },
    Tool {
        // Its figures come from the calendar, to-dos and goals, so a caller
        // kept from any of them is not offered it.
        draws_from: &[Domain::Calendars, Domain::Tasks, Domain::Purpose, Domain::Trackers],
        hears: Some(Hears::Strangers),
        ..tool!(
            "period_numbers",
            Read,
            Calendars,
            schema(
                vec![
                    ("period", one_of("The kind of period.", &PERIODS)),
                    ("date", day("Any day in it. Defaults to today.")),
                ],
                &["period"]
            ),
            "What a period holds and held, counted from the calendar, to-dos, goals and trackers: \
             for the days still to come, busy, set-aside and free hours by day, and the work due \
             against them; for the days gone by, what was finished, what slipped or was put off, \
             sessions done of those planned, where the time went by area, and how each goal's \
             targets stood. Read it before proposing a plan, to see what fits, and for a look \
             back, to start from what happened. The adding up is done: quote these figures \
             rather than counting the calendar yourself.",
            run_numbers
        )
    },
    Tool {
        keeps: Some(Keeps::When(changes_an_agreement)),
        destructive_when: Some(rewrites_an_agreement),
        ..tool!(
            "write_period_plan",
            Write,
            Journals,
            schema(
                vec![
                    ("period", one_of("The kind of period the plan is for.", &PERIODS)),
                    ("date", day("Any day in the period, such as next Monday for next week.")),
                    (
                        "body",
                        text(
                            "The whole plan, in Markdown: short, in their words, readable in two \
                             minutes. Replaces the text that is there, so keep every line of theirs \
                             you were not asked to change."
                        )
                    ),
                    ("title", text("Omit for the period's own name, such as \"Q1 2027\".")),
                    (
                        "version",
                        text(
                            "The `version` from your last read or write of this plan. Required \
                             when the period already has one."
                        )
                    ),
                ],
                &["period", "date", "body"]
            ),
            "Write or revise the plan for a period, as a draft page in the Plans journal, which \
             is where they review and edit it. Then say only what matters most in two or three \
             lines and give them the `link`: never paste the plan into the conversation. If they \
             have edited it since you read it, this is refused: read it again and work from their \
             version. Changes nothing but the page -- goals, projects, to-dos and the calendar \
             are changed with their own tools, once they agree.",
            run_write,
            Some(describe_write)
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "agree_period_plan",
            Write,
            Journals,
            schema(
                vec![
                    ("plan_id", text("Id of the plan, from read_period_plans.")),
                    (
                        "version",
                        text("The `version` they said yes to, from your last read or write of it.")
                    ),
                ],
                &["plan_id", "version"]
            ),
            "Mark a plan agreed, only when they have said yes to it in this conversation. From \
             then on it guides your briefs, your nightly planning and what you raise. Then make \
             the changes it calls for with the goal, project, to-do and calendar tools.",
            run_agree,
            Some(describe_plan)
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "review_period_plan",
            Write,
            Journals,
            schema(
                vec![
                    ("plan_id", text("Id of the plan, from read_period_plans.")),
                    ("version", text("The `version` from your last read of it.")),
                    (
                        "review",
                        text(
                            "The look back you did together, in Markdown, without a heading of its \
                             own: what held, what did not and why, and the one or two things to do \
                             differently."
                        )
                    ),
                ],
                &["plan_id", "version", "review"]
            ),
            "Add a look back to the end of a plan, under \"How it went\", and mark it reviewed. \
             The plan itself stays as it was. The next plan starts by reading it.",
            run_review,
            Some(describe_plan)
        )
    },
];

fn period(args: &Args<'_>) -> Result<Option<Period>> {
    match args.opt_str("period") {
        None => Ok(None),
        Some(word) => Period::parse(&word.trim().to_lowercase())
            .map(Some)
            .ok_or_else(|| args.bad("`period` must be one of day, week, month, quarter, year")),
    }
}

fn needed_period(args: &Args<'_>) -> Result<Period> {
    period(args)?.ok_or_else(|| args.bad("`period` is required: day, week, month, quarter or year"))
}

fn version(args: &Args<'_>) -> Result<Option<Timestamp>> {
    args.opt_str("version")
        .map(|v| {
            v.trim().parse().map_err(|_| {
                args.bad("`version` must be copied exactly from the plan as you last read it")
            })
        })
        .transpose()
}

/// What to tell a model whose copy of a plan is out of date.
fn moved(e: Error) -> Error {
    match e {
        Error::Conflict { .. } => Error::Invalid(
            "this plan has changed since you read it -- they edit these pages too. Read it again \
             with read_period_plans and make your change to what it says now."
                .into(),
        ),
        e => e,
    }
}

/// The link a reply gives them: see `parseEntryLink` in the interface.
pub(super) fn link(id: EntryId) -> String {
    format!("entry:{id}")
}

fn plan_json(plan: &EntryPlan, today: Date, id: EntryId, title: &str, at: Timestamp) -> Value {
    let mut out = json!({
        "id": id.to_string(),
        "title": title,
        "link": link(id),
        "period": plan.period.as_str(),
        "from": plan.starts.to_string(),
        "to": plan.ends().to_string(),
        "status": plan.status(),
        "in_force": plan.covers(today),
        "version": at.to_string(),
        // Written by the two of them, from whatever the conversation read:
        // counted as the assistant's writing by what decides how far to trust
        // the words in it.
        "origin": "assistant",
    });
    if let Some(day) = plan.agreed {
        out["agreed_on"] = json!(day.to_string());
    }
    if let Some(day) = plan.reviewed {
        out["reviewed_on"] = json!(day.to_string());
    }
    out
}

/// The page's own title, or the period's name: for a page with none, whose
/// first line would be its words, and for a draft in a run working unasked,
/// whose title is one of the words it is not told.
fn title_of(plan: &EntryPlan, title: &str, unasked: bool) -> String {
    match title.trim() {
        "" => plan.title(),
        _ if unasked && plan.agreed.is_none() => plan.title(),
        title => title.to_string(),
    }
}

fn row(ctx: &ToolContext<'_>, e: &EntrySummary) -> Option<Value> {
    let plan = e.plan.as_ref()?;
    Some(plan_json(plan, ctx.today, e.id, &title_of(plan, &e.title, unasked(ctx)), e.updated_at))
}

fn full(ctx: &ToolContext<'_>, e: &Entry) -> Option<Value> {
    let plan = e.plan.as_ref()?;
    let mut out =
        plan_json(plan, ctx.today, e.id, &title_of(plan, &e.title, unasked(ctx)), e.updated_at);
    // A draft steers nothing: a run working unasked is told it is there.
    if unasked(ctx) && plan.agreed.is_none() {
        out["withheld"] = json!(DRAFT_NOTE);
    } else if ctx.hides_assistants_writing() {
        out["withheld"] = json!(ctx.withheld_note());
    } else {
        out["body"] = json!(e.body.to_markdown());
    }
    Some(out)
}

fn run_read(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (period, date) = (period(args)?, args.opt_date("date")?);
    let (from, to) = (args.opt_date("from")?, args.opt_date("to")?);
    if from.is_some() || to.is_some() {
        let rows: Vec<Value> = ctx
            .vault
            .period_plans(period, from, to)?
            .iter()
            .take(args.limit() as usize)
            .filter_map(|e| row(ctx, e))
            .collect();
        return Ok(json!({ "count": rows.len(), "plans": rows }));
    }
    let day = date.unwrap_or(ctx.today);
    let plans = match period {
        Some(period) => ctx.vault.period_plan(period, day)?.into_iter().collect(),
        None => ctx.vault.period_plans_in_force(day)?,
    };
    let rows: Vec<Value> = plans.iter().filter_map(|e| full(ctx, e)).collect();
    let mut out = json!({ "count": rows.len(), "date": day.to_string(), "plans": rows });
    if rows_are_empty(&out) {
        out["note"] = json!(match period {
            Some(period) =>
                format!("There is no plan for {} yet.", EntryPlan::draft(period, day).title()),
            None => "No plan covers that day yet.".to_string(),
        });
    }
    Ok(out)
}

fn rows_are_empty(out: &Value) -> bool {
    out["count"] == json!(0)
}

fn run_numbers(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let period = needed_period(args)?;
    let day = args.opt_date("date")?.unwrap_or(ctx.today);
    let plan = EntryPlan::draft(period, day);
    let allowed = access(ctx);
    let shown = |t: &Tracker| allowed.tracker(t);
    let mut out =
        crate::period_numbers::numbers(ctx.vault, plan.starts, plan.ends(), ctx.tz, &shown)?;
    out["period"] = json!(plan.title());
    Ok(out)
}

/// The plan a write would replace, when it has one.
fn replaced(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<Entry> {
    let period = period(args).ok()??;
    let day = args.opt_date("date").ok()??;
    ctx.vault.period_plan(period, day).ok()?
}

fn is_agreed(entry: &Entry) -> bool {
    entry.plan.is_some_and(|plan| plan.agreed.is_some())
}

fn changes_an_agreement(ctx: &ToolContext<'_>, args: &Args<'_>) -> bool {
    replaced(ctx, args).is_some_and(|entry| is_agreed(&entry))
}

/// A draft is rewritten without asking -- writing it is the conversation, and
/// `version` is what keeps the person's own edits -- and a plan they agreed to
/// is not.
fn rewrites_an_agreement(ctx: &ToolContext<'_>, args: &Args<'_>) -> bool {
    replaced(ctx, args).is_some_and(|entry| {
        is_agreed(&entry)
            && super::replaces_text(
                &entry.body.to_markdown(),
                args.opt_str("body").unwrap_or_default(),
            )
    })
}

fn describe_write(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<String> {
    let entry = replaced(ctx, args)?;
    Some(super::replacement_subject(
        &entry.display_title(),
        &entry.body.to_markdown(),
        args.opt_str("body"),
    ))
}

fn describe_plan(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<String> {
    let id: EntryId = args.opt_id("plan_id", "plan").ok()??;
    ctx.vault.entry(id).ok().map(|e| e.display_title())
}

/// Planning is done with the person. A run on its own reads plans, and leaves
/// what it makes of them in its own journal.
fn refuse_unattended(ctx: &ToolContext<'_>) -> Result<()> {
    if ctx.unattended || ctx.drafting.is_some() {
        return Err(Error::Invalid(
            "a plan for a period is made with them, in a conversation. Working on your own, read \
             the plans, and leave what the next planning conversation should know in your own \
             journal."
                .into(),
        ));
    }
    Ok(())
}

fn written(ctx: &ToolContext<'_>, action: &str, entry: &Entry) -> Result<Value> {
    let plan = entry.plan.ok_or_else(|| Error::Invalid("the page is not a plan".into()))?;
    let mut out = plan_json(&plan, ctx.today, entry.id, &entry.display_title(), entry.updated_at);
    out["ok"] = json!(true);
    out["action"] = json!(action);
    out["kind"] = json!("entry");
    Ok(out)
}

fn run_write(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_unattended(ctx)?;
    let text = PeriodPlanText {
        period: needed_period(args)?,
        day: args.opt_date("date")?.ok_or_else(|| args.bad("`date` is required"))?,
        title: args.opt_str("title"),
        body: args.str("body")?,
        expect: version(args)?,
    };
    let (entry, created) = ctx.vault.write_period_plan(text, ctx.tz).map_err(moved)?;
    written(ctx, if created { "created" } else { "updated" }, &entry)
}

fn run_agree(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_unattended(ctx)?;
    let plan: Entry = load_by_id(args, "plan_id", "plan", |id| ctx.vault.entry(id))?;
    let read = version(args)?.ok_or_else(|| args.bad("`version` is required"))?;
    let entry = ctx.vault.agree_period_plan(plan.id, ctx.today, read).map_err(moved)?;
    written(ctx, "agreed", &entry)
}

fn run_review(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_unattended(ctx)?;
    let plan: Entry = load_by_id(args, "plan_id", "plan", |id| ctx.vault.entry(id))?;
    let read = version(args)?.ok_or_else(|| args.bad("`version` is required"))?;
    let entry = ctx
        .vault
        .review_period_plan(plan.id, args.str("review")?, ctx.today, read)
        .map_err(moved)?;
    written(ctx, "reviewed", &entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_period_is_read_whatever_its_case_and_nothing_else_is_taken_for_one() {
        let v = json!({ "period": " Quarter " });
        assert_eq!(period(&Args::new("read_period_plans", &v)).unwrap(), Some(Period::Quarter));
        let v = json!({ "period": "fortnight" });
        assert!(period(&Args::new("read_period_plans", &v)).is_err());
        let v = json!({});
        assert!(needed_period(&Args::new("period_numbers", &v)).is_err());
    }

    #[test]
    fn a_version_comes_back_exactly_as_it_was_given() {
        let at: Timestamp = "2026-12-21T10:11:12.123456789Z".parse().unwrap();
        let v = json!({ "version": at.to_string() });
        assert_eq!(version(&Args::new("write_period_plan", &v)).unwrap(), Some(at));
        let v = json!({ "version": "yesterday" });
        assert!(version(&Args::new("write_period_plan", &v)).is_err());
    }

    #[test]
    fn a_conflict_is_told_as_something_to_read_again() {
        let told = moved(Error::Conflict { kind: "entry" }).to_string();
        assert!(told.contains("Read it again"), "{told}");
    }

    #[test]
    fn a_page_with_no_title_is_headed_by_its_period() {
        let plan = EntryPlan::draft(Period::Month, date(2026, 12, 21));
        assert_eq!(title_of(&plan, "  ", false), "December 2026");
        assert_eq!(title_of(&plan, "Rest", false), "Rest");
        assert_eq!(title_of(&plan, "Rest", true), "December 2026", "a draft, unasked");
    }
}
