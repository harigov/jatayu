# Planning with the assistant

The assistant helps plan a week, a month, a quarter or a year, critiques a
plan, and looks back on one.

## Decisions

- **The plan is a page; the work is in the records.** A plan is an entry in one
  standard journal, *Plans*. It holds the thinking. Goals, projects, to-dos and
  the calendar hold what is to be done, and change only after a plan is agreed.
  Nothing has to be kept in step.
- **The journal is standard.** The vault makes it with the first plan. It keeps
  its name and cannot be deleted. Its pages can be edited, moved and deleted
  like any entry: a plan nobody may touch is the assistant's and not theirs.
- **The assistant always reads it**, whatever the learning switches say, but as
  plans. It is not the person's diary: "All entries", Karma, insights, learning
  and keeping in touch leave it out, as they do the assistant's own journal.
- **Marks belong to the vault.** `Entry.plan` (`EntryPlan`: period, first day,
  agreed, reviewed) is set by `write_period_plan`, `review_period_plan` and
  `mark_period_plan` only. Saving an entry keeps what is stored.
- **Nobody's edit is lost.** Rewriting needs the `version` that was read, and is
  refused when the page has changed since. Agreeing needs it too: a yes covers
  the words that were read, the title among them.
- **A draft steers nothing.** Unattended runs are told a draft exists and never
  its words. An agreed plan is read in full. Agreeing and changing an agreed
  plan count as `Keeps`: asked about once a stranger's words are in the
  conversation, never open over MCP.
- **Planning needs the person.** Unattended runs may read plans, not write them.
  The assistant does not start planning sessions by itself.
- **The method is a skill** (`skills/planning.md`), standard: there without
  adding it. The arithmetic is code (`period_numbers`).
- Weeks start on Monday, as everywhere in the core.

## Where things are

| What | Where |
|---|---|
| Type, titles, status | `jatayu-core/src/period_plan.rs` |
| Vault rules | `jatayu-core/src/vault/period_plans.rs` |
| Numbers | `jatayu-core/src/period_numbers.rs` |
| Tools (kit `planning`) | `jatayu-core/src/agent/tools/period_plans.rs` |
| Standard skills | `skill_library::{STANDARD, with_standard}` |
| Plans in unattended runs | dream, brief and proactive digests |
| Command | `mark_entry_plan` |
| Chat links | `[title](entry:<id>)` |

## Left out, on purpose

- A calendar preview of a proposed week.
- Settings for working hours: free time is counted between eight and eight, as
  in the briefs.
- Sessions the assistant starts itself.
