# Goals and plans

Replaces the "driven goal" (Drive) and moves targets from trackers onto goals.
Adds plans with facts and versions, experiments, sessions, repeating to-dos,
pins, taper steps for medications, and more personal records. Existing vaults
are migrated on unlock and keep working.

Designed with Hari on Dec 18–19 2026. Fable 5.2, GPT 5.6 Terra and Gemini Neon
each reviewed it over three rounds.

## 1. The idea

**The assistant plans; code counts and keeps the clock.**
- Code owns:
  - anything that must exist on time: repeats, doses, deadlines, placeholders;
  - every number.
- The assistant owns judgment: plans, the next sessions, rescheduling, reviews,
  verdicts.
- A missed nightly run degrades quality; it never makes things disappear.

The words people see:
- **Goals** (each may have a **Plan**), **Experiments**, **To-dos** and
  **Projects**, **Calendar**, **Stats** and **Check-ins**.
- **Areas** are a filter.
- Goals sit on two shelves: **Reaching for** (has a date) and **Keeping up**
  (no date).
- A to-do written from a plan is a **session**.

Rules:
- **A target counts what happened; a repeat puts a thing on a day.** Habits are
  Keeping-up goals with a target and no plan. A repeating to-do is only for
  something with a real date, like rent.
- **Ramps live in plan facts; targets are the destination.** Weights, weekly
  volume and a savings amount are facts. "≥ 3 sessions a week" and "$5k by Dec"
  are targets.
- **The attention dial on each goal:**
  - **Quiet**: counts only.
  - **Nudge**: writes sessions that follow the approved plan, reminds, and
    proposes moves and plan changes.
  - **Push** ("hold me to it"): also moves sessions and blocks on its own, and
    chases.
  - On every setting, strategy changes need the person.
- **What the assistant may do (enforced in code):**
  - **On its own**, logged with a reason and undoable: write, move and delete
    unpinned sessions it wrote, within the plan's guardrails; schedule the
    person's own to-dos; update plan facts using the calculator; write reviews
    and draft verdicts.
  - **Needs the person**, meaning it may happen in a chat but never in an
    unattended run: goal, target, date or dial changes; plan strategy changes;
    creating or changing a repeat; anything about medication; events with
    other people; pinned or time-sensitive items; deleting anything the person
    wrote.
  - **Never**: arithmetic in its head (it must use `calculate`); writing or
    moving a dose.
- **Pins are set by field when the person edits:**
  - changing a date or time sets the *time* pin;
  - changing a session's items sets the *content* pin;
  - changing a title sets nothing;
  - unpinning is one tap.

## 2. Decisions made during research (binding for every work package)

1. **No SQL schema step.**
   - Goal, Tracker, Task, TimeBlock and Medication are sealed JSON plus a few
     clear columns. Every new field lives in the sealed JSON as
     `#[serde(default, skip_serializing_if = …)]`.
   - Old builds ignore unknown fields, as with every earlier sealed change.
2. **Legacy fields stay readable until a later release.**
   - `Goal.drive: Option<Drive>` keeps the `Drive`, `DriveStage` and
     `DriveRecord` types, and `Tracker.targets` and `Tracker.karma` stay as
     they are.
   - Only the migration reads them.
   - The migration empties them (drive → `None`, targets → `[]`, karma →
     `None`), which also makes it idempotent.
   - No other code may read or write them. Their doc comments say "legacy".
3. **New types live in `crates/jatayu-core/src/plan.rs`:** `Attention`,
   `GoalTarget`, `Plan`, `PlanFact`, `FactChange`, `PlanVersion`, `Experiment`
   and friends. `Goal` gains fields. No new `RecordKind`, change `Kind` or
   AAD label: everything is embedded in `Goal` and reuses `Goal / Updated`.
4. **Targets on a goal: `GoalTarget { metric: TrackerId, target: Target, karma: Option<i32> }`.**
   - Karma stays per tracker, as today, and is carried on the goal target.
     When a goal has several targets on one metric, the first `Some` wins, so
     scoring is exactly the same as before the migration.
   - `Target` is unchanged.
5. **Existing goals that were not driven become `Quiet`.** They were passive
   before.
   - Driven goals (`Kickoff` or `UnderWay`) become `Push`.
   - Paused or finished drives become `Quiet`.
   - New goals made after this change are `Nudge`.
   - The serde default is `Quiet`, so old payloads read as Quiet.
6. **Sessions are tasks with `session: Some(Session { goal_id, … })` and `purpose: None`.**
   - Because their purpose is empty, the SQL roll-ups for goals and areas
     never count them.
   - The blocks that place them on the calendar carry the goal as their
     purpose, so time spent still counts towards the goal.
   - Sessions show on Today, Upcoming, Calendar and the goal's Plan tab. Every
     backlog list (Inbox, All, a project, a goal's projects) hides them.
   - Done-counts computed in Rust skip them.
   - They are marked filed (`filed: Some(FilingMark::…)`) so the filing sweep
     ignores them, and they are never `time_sensitive`.
7. **"How did it go?"**
   - It is stored on the session as `effort: Option<u8>` (1–10) and `felt`
     (a note).
   - When the session is linked to a workout, the workout's `effort` is
     filled in too.
   - It is not a tracker reading. A derived metric over session effort can
     come later.
8. **A repeat moves forward when the task is completed.**
   - When a task with a `repeat` goes to Done, the vault writes the next
     occurrence as a new task: same fields, new id, status Open, origin
     `Repeat`, next due date.
   - The completed task drops its `repeat`, so saving it again doesn't make a
     second copy.
   - `count` on a calendar rule is not supported for task repeats
     (`validate` refuses it); `until` is honoured.
   - Overdue repeats stay overdue: no catch-up rows.
9. **Who wrote a change decides whether a pin is set.**
   - `Vault::save_task_by_owner` and `save_block_by_owner` set pins from what
     changed. Service commands use these.
   - `save_task` and `save_block` never pin. Tools and code use them.
   - The incoming `pins` value from the owner is respected, so unpinning
     works.
10. **The experiment's intervention lives in exactly one place.**
    - It lives in the plan, the Medication or a repeating task.
    - The `Experiment` only links to it (`changes`).
    - Experiments are stored on the goal.
    - A curiosity experiment gets a Quiet goal, which the assistant creates
      when it starts the experiment.
11. **Facts updates are not plan versions.**
    - Facts carry their own light log, capped.
    - A version records a change to `prose` or `guardrails`, with a reason.
12. **PRs**: add `LongestDistance`, `LongestDuration` and `FastestPace` per
    activity to the existing `records()`.
    - Tests are sessions with `test: true`.
    - The assistant compares test results and PRs with the goal in its
      reviews and writes them into plan facts.
    - A target on a PR metric is **later**.
13. **Medication taper**: `Medication.dose_steps: Vec<DoseChange>` holds dated
    future steps.
    - Only the person writes them, by saving the medication.
    - A daily pass applies each step whose date has come: it sets
      `dose`/`strength` through the existing save path, so `history` records
      it, and removes the step.
    - `schedule::dose_on(med, date)` resolves the amount for any date.
    - The assistant cannot write medications (unchanged).
14. **The watchdog** (code, daily):
    - It applies to a goal with attention ≠ Quiet and a plan whose
      `planned_through` is set, when `planned_through < today + 3`.
    - It copies the shape of the last 7 days of that goal's sessions as
      placeholders: title, weekday, time and estimate, with **no items**.
    - Placeholders are `placeholder: true`. Tests are never copied, nothing
      goes past the goal's `horizon`, and it fills at most 7 days.
    - It sets `planned_through` to the last day it filled.
15. **Wording: "Check-in" in the interface means a manual tracker** (a
    question you answer). Mind's PHQ/GAD `EntryKind::Checkin` keeps its own
    name in its own screens.

## 3. Data shapes (Rust, all camelCase serde, `JsonSchema` under `schema`)

```rust
// plan.rs
pub enum Attention { #[default] Quiet, Nudge, Push }
pub struct GoalTarget { pub metric: TrackerId, pub target: Target, pub karma: Option<i32> }
pub struct Plan {
    pub prose: String,                 // markdown, ≤ MAX_PLAN_CHARS (8000)
    pub facts: Vec<PlanFact>,          // ≤ MAX_FACTS (40)
    pub fact_log: Vec<FactChange>,     // ≤ MAX_FACT_LOG (200), oldest dropped
    pub guardrails: String,            // ≤ MAX_GUARDRAILS_CHARS (1000)
    pub skill_id: Option<SkillId>,
    pub planned_through: Option<Date>, // only for plans that write sessions
    pub versions: Vec<PlanVersion>,    // ≤ MAX_PLAN_VERSIONS (30), oldest dropped
    pub legacy_note_id: Option<NoteId>,// drive's plan note, until the migration copies it
}
pub struct PlanFact { pub key: String, pub value: String, pub on: Date }
pub struct FactChange { pub on: Date, pub key: String, pub from: Option<String>, pub to: Option<String>, pub reason: String }
pub struct PlanVersion { pub on: Date, pub prose: String, pub guardrails: String, pub reason: String }

pub struct Experiment {
    pub id: String,                    // "x" + 8 hex chars, unique within the goal
    pub question: String,              // ≤ 300
    pub measures: Vec<TrackerId>,      // outcome metrics; empty = the goal's target metrics
    pub exposure: Option<Exposure>,
    pub baseline: Baseline,
    pub created: Date,
    pub started: Option<Date>,         // the change began (None while collecting)
    pub check_by: Date,
    pub changes: Vec<ExperimentChange>,
    pub status: ExperimentStatus,
    pub verdict: Option<Verdict>,
    pub decision: Option<Decision>,    // the person's keep/drop
}
pub enum Exposure { Tracker { id: TrackerId }, Medication { id: MedicationId }, Sessions }   // tag = "kind"
pub enum Baseline { Window { from: Date, to: Date }, Collect { days: u32 } }               // tag = "kind"
pub enum ExperimentChange { PlanVersion { on: Date }, Medication { id: MedicationId }, Task { id: TaskId } } // tag = "kind"
pub enum ExperimentStatus { Collecting, Running, Concluded, Abandoned }
pub struct Verdict { pub outcome: Outcome, pub text: String, pub on: Date }
pub enum Outcome { Helped, DidNot, Inconclusive }
pub enum Decision { Keep, Drop }

// purpose.rs, Goal gains (all serde default + skip when empty/default):
pub why: String, pub attention: Attention, pub targets: Vec<GoalTarget>,
pub reviews: Vec<GoalReview>, pub plan: Option<Plan>, pub experiments: Vec<Experiment>,
// legacy, read only by the migration:
pub drive: Option<Drive>,

// task.rs, Task gains:
pub repeat: Option<Repeat>, pub session: Option<Session>, pub origin: TaskOrigin, pub pins: Pins,
pub struct Repeat { pub every: RepeatEvery, pub time: Option<Time> }
pub enum RepeatEvery { Calendar { rule: Recurrence }, SinceLastDone { days: u32 } }     // tag = "kind"
pub struct Session {
    pub goal_id: GoalId, pub items: Vec<SessionItem>, pub test: bool,
    pub activity: Option<Activity>, pub placeholder: bool,
    pub workout_id: Option<WorkoutId>, pub unlinked: bool,
    pub effort: Option<u8>, pub felt: String,
}
pub struct SessionItem { pub what: String, pub target: String }  // "Squat", "5×5 @ 140 kg"
pub enum TaskOrigin { #[default] User, Assistant, Plan, Repeat }
pub struct Pins { pub time: bool, pub content: bool }
// TimeBlock gains: pub pinned: bool
// Medication gains: pub dose_steps: Vec<DoseChange>
// PersonalRecordKind gains: LongestDistance, LongestDuration, FastestPace
```

Read models (also in `plan.rs`):

```rust
pub struct TargetLine { pub goal_id: GoalId, pub goal_title: String, pub tracker: Tracker,
                        pub target: Target, pub karma: Option<i32>, pub progress: TargetProgress }
pub struct ExperimentDraft { pub question: String, pub measures: Vec<TrackerId>, pub exposure: Option<Exposure>,
                             pub baseline: Baseline, pub check_by: Date, pub changes: Vec<ExperimentChange> }
pub struct ExperimentUpdate { pub status: Option<ExperimentStatus>, pub verdict: Option<Verdict>,
                              pub decision: Option<Decision>, pub check_by: Option<Date>, pub started: Option<Date> }
pub struct ExperimentRow { pub goal_id: GoalId, pub goal_title: String, pub experiment: Experiment }
pub struct ExperimentNumbers {
    pub experiment_id: String, pub before: DateSpan, pub during: DateSpan,
    pub measures: Vec<MeasureComparison>, pub exposure: Option<ExposureNumbers>,
    pub other_changes: Vec<String>, pub inconclusive_because: Option<String>,
}
pub struct DateSpan { pub from: Date, pub to: Date }
pub struct MeasureComparison { pub tracker_id: TrackerId, pub name: String, pub unit: String,
                               pub before: Sample, pub during: Sample, pub change: Option<f64>, pub effect: Option<f64> }
pub struct Sample { pub days: u32, pub mean: Option<f64>, pub sd: Option<f64> }
pub struct ExposureNumbers { pub expected: u32, pub done: u32, pub ratio: f64 }
```

The experiment's numbers are computed in code; the method is pinned by tests.
- **Before:**
  - `Window` gives its own `from..=to`.
  - `Collect` gives `created .. started-1`.
  - Otherwise, the same number of days as during, just before `started`.
- **During:** `started ..= min(today, check_by)`.
- **Per measure:** daily values from `tracker_days`, counting only days that
  have a value. Mean and sample sd. `change = during.mean − before.mean`.
  `effect = change / pooled sd`, left out when the sd is 0 or there are fewer
  than 2 days.
- **Exposure:**
  - Tracker: days with a value / days during.
  - Medication: taken doses / scheduled doses during, from
    `medication_adherence`.
  - Sessions: the goal's sessions done / due during.
- **`inconclusive_because`**, the first that applies:
  - "fewer than 7 days before";
  - "fewer than 7 days during";
  - "the change was kept on fewer than 70% of days".
- **`other_changes`:**
  - plan versions during the window that aren't linked;
  - medications whose `history` changed, or that started or stopped, during
    the window (excluding linked ones);
  - other experiments of the same goal that overlap.

## 4. Migration (`Vault::migrate_goals_and_plans`, on unlock)

Data-driven and idempotent.
- It starts with `self.writable()?`, returns the number of records it changed,
  and writes nothing when there is nothing to do.
- Writes go through the raw `put_back_*` paths, so they don't pin, bump
  activity or trigger the save-path rules.

1. **Drive.** For each goal with `drive: Some(d)`:
   - `why = d.why`; `reviews = d.reviews`;
   - attention: `Push` if `d.is_live()`, else `Quiet`;
   - `plan = Some(Plan { guardrails: d.rhythm, skill_id: d.skill_id, legacy_note_id: d.plan_note_id, .. })`,
     created only if any of those is non-empty or the drive was live;
   - `drive = None`.
2. **Plan notes.** For each goal whose `plan.legacy_note_id` is `Some(n)`:
   - if the note exists, `prose` = its Markdown (capped);
   - `legacy_note_id = None`;
   - the note itself is left alone (kept, still filed under the goal).
3. **Targets.** For each tracker with non-empty `targets` (archived trackers
   too):
   - **Owner goal:**
     - if `purpose` is `Goal(g)` and the goal exists, use it;
     - otherwise create a goal with id `GoalId` from the tracker's uuid,
       deterministic so a rerun finds it, and title = the tracker's name;
     - the new goal's area is the tracker's area if it was filed to one,
       otherwise the first area by sort order;
     - if there are no areas, create one named "Everyday";
     - attention `Quiet`, no horizon;
     - status `Dropped` if the tracker is archived, `Active` otherwise.
   - Append a `GoalTarget { metric: tracker.id, target, karma: (first only) tracker.karma }`
     for each target. Skip any already present, compared on
     (metric, per, tally, min, max).
   - Write the goal **first**, then clear the tracker's `targets` and `karma`.
   - If the tracker wasn't filed anywhere, file it under the new goal
     (`purpose = Goal`), so the goal's measures follow it.
4. It is called from:
   - `Service::unlocked` next to `upgrade_dream_routines`
     (crates/jatayu-service/src/service.rs);
   - the server vault in crates/jatayu-vault/src/system.rs;
   - after an import in jatayu-transfer, because old archives carry tracker
     targets.

   Errors are logged with `tracing::warn!` and never block the unlock.
5. Tests (crates/jatayu-vault/tests/goals_migration.rs):
   - build old shapes from raw JSON through `put_back_goal` /
     `put_back_tracker`;
   - migrate twice; the second run returns 0;
   - cover the ownership cases, archived trackers, the no-area case and the
     plan note copy;
   - the frozen vault still opens, and only its dumped goldens change.

## 5. Behaviour by part

### 5.1 Goals, plans, targets (core)
- **`save_goal` / `save_goals` (owner path)** keep these from the stored goal:
  `plan`, `experiments`, `reviews` and `drive`.
  - The owner may change `title`, `notes`, `why`, `horizon`, `status`, `area`,
    `attention`, `targets` and `sort_order`.
  - Targets are normalised at save, which needs the metric:
    - check scales: tally forced to `Days`;
    - derived sources: tally forced to `Value`;
    - empty targets dropped;
    - karma clamped to ±`HABIT_LIMIT`;
    - a target whose metric doesn't exist is refused.
- `vault/drive.rs` becomes `vault/plans.rs`:
  - `set_attention`, `write_plan` (makes a version), `set_plan_facts`
    (fact_log), `set_planned_through`, `add_goal_review`, `goal_progress`,
    `plan_sessions`, `goals_digest` (replaces `driven_goals_digest`; covers
    goals with attention ≠ Quiet) and `write_plan_placeholders`.
  - `GoalProgress.plan` is the plan prose. `measures` come from
    `goal.targets`, plus trackers filed to the goal that have a check-in
    question.
  - Sessions planned or done this week are session tasks of the goal, plus
    goal-filed blocks, as before.
- `vault/trackers.rs`:
  - `target_progress(&[Tracker])` becomes
    `goal_targets_progress(&[Goal], today) -> Vec<TargetLine>`;
  - `merge_trackers` repoints `GoalTarget.metric` and `Experiment.measures`;
  - `delete_tracker` drops goal targets that name the tracker.
- `habit.rs`, `karma.rs` and `vault/karma.rs` read goal targets.
  - A habit view is (tracker, targets, karma), grouped by (goal, metric).
  - Results must equal what scoring gave before the migration.

### 5.2 Tasks, repeats, sessions, pins (core + store)
- `Recurrence::next_after(&self, seed: Date, after: Date) -> Option<Date>` lives
  in recurrence.rs.
- **Repeat materialisation** happens in `save_task` and `save_tasks`, on a
  stored status other than Done going to Done (decision 8).
  - Next date:
    - for Calendar: `rule.next_after(seed = old due or completion date, after = max(old due, completion date))`;
    - for SinceLastDone: completion date + days.
  - It must not count a deferral.
- **Pins** are set in `save_task_by_owner` and `save_block_by_owner`
  (decision 9).
  - Task: a change to `due_date`, `due_time` or `start_date` sets
    `pins.time`; a change to `session.items` or `session.test` sets
    `pins.content`.
  - Block: a change to `start`, `end` or `local_date` sets `pinned`.
  - Incoming pins are OR-ed with the detected ones, except that when *only*
    the pins differ, the incoming value wins (unpin).
- **`Task::keep_server_fields`** also keeps `origin`, `session.workout_id`,
  `session.unlinked` and `session.placeholder`.
- **`TaskQuery`** gains:
  - `sessions: Option<bool>`: None = any, false = exclude, true = only;
  - `session_goal: Option<GoalId>`.

  Either one forces the memory pass in store-sql `list_tasks`.
- **Session matching** is `Vault::match_sessions(from, to)`.
  - It looks at open, not-unlinked session tasks due in the window, and at the
    non-hidden workouts on the same local day (vault tz).
  - The activity must match. A session with no activity matches a workout
    with exercises.
  - The nearest start time wins. A match is marked Done, its `workout_id` set
    and `completed_at` = the workout's end.
  - It is idempotent.
  - `unlink_session` marks a session unlinked and reopens it.
  - `record_session(id, effort, felt)` writes the result and fills the linked
    workout's `effort`.
- **Done-counts in Rust skip sessions:**
  - `vault/trackers.rs` `tasks_done_days`;
  - `vault/karma.rs`;
  - the plan's `tasks_done_this_week`;
  - the brief's done list;
  - growth `follow_through`.

### 5.3 Health and experiments (core)
- `training.rs`: new PR kinds, per activity, from `Workout.distance_m`,
  duration and pace (for runs and walks of at least 1 km).
- `schedule.rs`: `dose_on`. `days_left` and `log_dose`'s default amount use
  it.
- `vault/health/care.rs`: `apply_dose_steps(today)`.
- `vault/health/data.rs`: after `save_workout` and after `ingest_health`,
  outside the health gate, call `match_sessions` for the affected days.
- `vault/experiments.rs`:
  - `start_experiment`;
  - `update_experiment` (an owner or tool edit; status changes are checked);
  - `experiments`;
  - `experiment_numbers` (section 3);
  - `advance_experiments(today)`, which moves Collecting to Running once the
    baseline days have passed (`started = created + days`) and returns the
    count.
- The pure statistics go in `crates/jatayu-core/src/experiment.rs`
  (`sample`, `compare`, `effect`), with unit tests.

### 5.4 Assistant (core)
- **`agent/tools/drive.rs` is replaced by `agent/tools/plan.rs`.**

| Tool | Effect | When it may run |
|---|---|---|
| `goal_progress` | Read | anywhere |
| `set_attention` | Write | chat only |
| `write_plan` (prose and/or guardrails, reason, skill) | Write | chat only; the kickoff conversation uses it |
| `set_plan_facts` | Write | direct in dreams |
| `plan_sessions` | Write | direct in dreams when attention ≥ Nudge |
| `review_goal` | Write | direct in the weekly dream |
| `start_experiment` | Write | chat only |
| `experiment_numbers` | Read | anywhere |
| `conclude_experiment` (outcome, text) | Write | direct in dreams; drafts the verdict, never the decision |
| `calculate` | Read | anywhere |
| `set_check_in` | Write | unchanged; moves to trackers.rs |

  - `plan_sessions` takes `{goal, sessions: [{title, date, time?, minutes?, items:[{what,target}], test?, activity?}], planned_through, replace?}`.
    - It writes session tasks with origin `Plan`.
    - It refuses dates past the horizon.
    - It never deletes or edits pinned sessions or ones the person wrote.
    - With `replace`, it first deletes unpinned, open, future plan sessions
      of that goal between the first date and `planned_through`.
    - Each run counts against `MAX_DIRECT_MOVES`, as one move per session.
  - `calculate` evaluates `+ - * / ^ ( )`, `round(x, n)`, `min`, `max` and
    `floor`/`ceil` with a small parser. No new dependency.
- **`set_target`** becomes `{goal, tracker | measure, per, min?, max?, tally?, tiny?, karma?, remove?}`
  and writes `Goal.targets`. Chat only. With `measure` (time, finished,
  screen, health, workouts, tasks_done, new) instead of `tracker`, it finds
  the tracker that already counts it or makes one filed under the goal, as
  the old tool did.
- **`tasks.rs` and `time.rs`:**
  - `create_task` and `update_task` gain `repeat` (chat only; refused in
    dreams) and `session`.
  - `list_tasks` gains `sessions`.
  - The direct-move rules refuse anything with `pins.time`, blocks with
    `pinned`, time-sensitive tasks, and sessions whose goal has attention
    `Quiet`. Plan sessions may be moved directly only when the goal is `Push`.
  - `task_origin()` reads the new field first.
- **Allow-lists and catalogue tests to update:**
  - the `Drafting::direct` list in tools/mod.rs;
  - the dream tool lists in `scheduler.rs`;
  - `REFUSED_WHILE_DRAFTING`;
  - `COVERED` (partial_patch);
  - kits;
  - not-over-MCP in jatayu-server.
  - Plans and experiments are owner-only, never over MCP.
- **Prompts:**
  - Rename "driving" to plans and attention throughout:
    `proactive/prompts.rs` (`DRIVING`, `KICKOFF`), `dream.rs` (nightly step 6,
    weekly step 8, monthly step 5, the digest heading "Goals with plans",
    picture heading "## Goals I'm helping with"), `agent/prompt.rs` and
    `agent.rs`.
  - **Nightly:**
    - for each goal with a plan and attention ≥ Nudge, read `goal_progress`;
    - update facts from what was logged, with `calculate`;
    - top up sessions to 1–2 weeks with `plan_sessions`;
    - refresh placeholders;
    - move missed sessions (once on Push only; see `doing-not-asking.md`);
    - draft verdicts for experiments past `check_by`.
  - **Weekly:** `review_goal` with a forecast for dated goals or a trend for
    ongoing ones, and propose any strategy change in the review's `next`.
    Never apply it.
  - **Daytime:** after a session ends, ask "How did it go?" with effort
    choices.
  - **Skills:** exercise-coaching.md, reading-goals.md and family-time.md now
    use `write_plan` and `plan_sessions`.

### 5.5 Service
- **domains/purpose.rs:**
  - remove `drive_goal` and `set_goal_drive`;
  - `save_goal(s)` carry the new owner fields;
  - add `save_goal_plan {id, prose, guardrails, reason}`,
    `start_experiment {goal, draft}`,
    `update_experiment {goal, experiment, change}`,
    `experiment_numbers {goal, experiment}` and `list_experiments`;
  - keep `goal_progress`.
- **domains/tasks.rs:**
  - `save_task(s)` and `save_block` call the owner paths;
  - add `record_session {id, effort, felt}` and `unlink_session {id}`.
- **Medication** steps travel inside `save_medication`. No new command.
- **scheduler.rs, a daily pass** (owner day, once per day, writable vault),
  which runs:
  - `apply_dose_steps`;
  - `advance_experiments`;
  - `write_plan_placeholders`;
  - `match_sessions(yesterday, today)` as a safety net.
- **Snapshots** (supervisor only): surface, wire_names, mcp, change_events.
- **Prompt builders:** `agent/prompt.rs` builds "standards" and priorities
  from `Goal.targets`; `proactive/digest.rs`; `brief.rs`.
- **The migration hook** in `service.rs` and `system.rs`.
- **jatayu-transfer:**
  - The goals part writes `why`, `attention` and targets as hidden tokens.
    Use the existing targets text format plus `@metric` with the tracker id,
    and the plan prose as an indented block.
  - Import reads them.
  - An import runs the migration afterwards, so old archives' tracker targets
    become goals.

### 5.6 Interface
- **The data layer** (types, stores, mocks, pure helpers, tests):
  - `types.ts` mirrors section 3.
  - The purpose store gains `setAttention`, `savePlan`, `startExperiment`,
    `updateExperiment`, `experimentNumbers`, `experiments` and `progress`.
  - The todo store gains `recordSession`, `unlinkSession` and `unpin`.
    Backlog scopes hide sessions.
  - `targets.svelte.ts` reads `goal.targets`.
  - `habits.ts` and `karma.ts` take targets plus a metric.
  - The dashboard's habit widgets read goal targets, and the group is named
    "Stats & check-ins".
  - Mocks mirror the migration: fixtures carry `goal.targets` and no tracker
    targets.
  - `goal-drive.ts` becomes `goal-plan.ts`; `mock-drive.ts` becomes
    `mock-plans.ts`.
  - Onboarding (`interview/apply.ts`) and `tracker-presets.ts` create a
    Keeping-up goal plus a tracker.
- **Components:**
  - `GoalsPane`: Reaching for and Keeping up shelves; a goal page with
    Overview, Plan and Experiments tabs; the dial (Quiet / Nudge / Push)
    replaces `GoalDrive`'s push control.
  - `GoalPlan.svelte`: prose (Markdown, editable), facts, guardrails, version
    history, upcoming sessions with "planned through" and "needs refresh".
  - `GoalExperiments.svelte`: list, start dialog, numbers, verdict,
    Keep / Drop.
  - An Experiments scope in `TodoNav` lists every experiment.
  - `TargetEditor` works on goal targets, with a metric picker.
  - `JournalSettings` loses its target and karma editors and links to the
    goal instead.
  - `TaskRow` / `TaskDetail`:
    - the session card (items, Test badge, "How did it go?" with 1–10 and a
      note, linked workout, unlink);
    - the repeat field (RepeatField plus "N days after done");
    - pin chips with unpin;
    - an origin hint.
  - `HealthMedicationEditor`: taper steps.
  - `OverviewWidget`: the renamed group and labels.

## 6. Work packages

Rules for every agent:
- **Do not run** cargo, npm, node, make, scripts/test.sh, svelte-check, or any
  build or test. Not even `node --check`. The supervisor builds and tests
  once, at the end.
- **Edit only the files you own.** If you need a change elsewhere, write it in
  your final report under "Needs outside my files", with the exact code.
- Read every signature you call before calling it. The foundation commit
  (section 7) has the types and stub methods. Fill stubs in place and never
  rename them.
- Keep comments in the house style:
  - say why, in plain sentences;
  - no TODOs, no `todo!()`, no `unimplemented!()`;
  - update doc comments that name Drive or tracker targets.
- Update or write tests in the files you own. Tests must not depend on the
  clock: pass `today` in.
- Don't commit. Don't touch snapshot JSON (`surface.json`, `mcp.json`,
  `change_events.json`, `wire_names.json`, `record-schema.json`, frozen
  goldens) or `ui/src/lib/generated/`.

| WP | Agent | Owns (create or edit) |
|---|---|---|
| **A1 goals core** | opencode deepseek | `crates/jatayu-core/src/vault/drive.rs` (→ rename to `vault/plans.rs`, update `vault/mod.rs` `mod` line only), `vault/purpose.rs`, `vault/migrate_goals.rs`, `vault/trackers.rs`, `habit.rs`, `karma.rs`, `vault/karma.rs`, `brief.rs`, `store/conformance/trackers.rs`, `store/conformance/purpose.rs`; tests `crates/jatayu-vault/tests/{driven_goals.rs → goal_plans.rs, trackers.rs, karma.rs, goals_migration.rs (new), brief.rs, dream.rs}`, `crates/jatayu-vault/tests/support/{fixture.rs,mod.rs}` |
| **A2 tasks core** | opencode deepseek | `crates/jatayu-core/src/vault/tasks.rs`, `vault/sessions.rs`, `recurrence.rs`, `store/tasks.rs`, `crates/jatayu-store-sql/src/tasks.rs`, `store/conformance/tasks.rs`, `completable.rs`; tests `crates/jatayu-vault/tests/{tasks*.rs, sessions.rs (new), repeats.rs (new)}` |
| **A3 assistant tools** | opencode deepseek | `crates/jatayu-core/src/agent/tools/{drive.rs → plan.rs, calc.rs (new), trackers.rs, purpose.rs, tasks.rs, time.rs, proactive.rs, mod.rs, kits.rs}`; tests `crates/jatayu-vault/tests/tools/*`, `crates/jatayu-vault/tests/drafting.rs` |
| **A4 prompts & dream** | opencode deepseek | `crates/jatayu-core/src/{dream.rs, agent.rs, agent/prompt.rs, agent/proactive/prompts.rs, agent/changes.rs}`, `crates/jatayu-core/skills/*.md` |
| **A5 health & experiments** | opencode deepseek | `crates/jatayu-core/src/health/{training.rs, schedule.rs}`, `vault/health/{care.rs, data.rs}`, `vault/experiments.rs`, `experiment.rs`; tests `crates/jatayu-vault/tests/{health_care.rs, health*.rs, experiments.rs (new)}` |
| **A6 service & transfer** | opencode deepseek | `crates/jatayu-service/src/{domains/purpose.rs, domains/tasks.rs, domains/trackers.rs, scheduler.rs, service.rs, agent/prompt.rs, agent/proactive/digest.rs, agent/gate.rs, agent/turn.rs, agent/tests.rs, filing.rs, glance.rs}`, `crates/jatayu-service/tests/{change_events.rs, dream.rs}`, `crates/jatayu-vault/src/system.rs`, `crates/jatayu-server/src/mcp.rs`, `crates/jatayu-transfer/src/parts/{purpose.rs, trackers.rs, tasks.rs}` + transfer tests |
| **U1 interface data** | Claude Sonnet | `ui/src/lib/**` except `generated/`, and `ui/scripts/**` |
| **U2 interface components** | Claude Sonnet | `ui/src/components/**` |

Foundation (supervisor, committed before launch; it compiles):
- `plan.rs` types, the `Goal`, `Task`, `TimeBlock` and `Medication` fields,
  `Task::is_session`, `Session::new`, `keep_server_fields` keeping `origin`
  and the session's `workout_id`, `unlinked` and `placeholder`;
- `vault/drive.rs` already renamed to `vault/plans.rs`; new modules
  registered: `vault/{plans, migrate_goals, sessions, experiments}.rs`,
  `crate::experiment`;
- stub methods with fixed signatures (below), each in its owner's file;
- the TS types in `ui/src/lib/types.ts` (`Attention`, `GoalTarget`, `Plan`,
  `PlanEdit`, `Experiment*`, `Repeat`, `Session`, `Pins`, `TaskOrigin`,
  `doseSteps`, `pinned`).

Fixed signatures (fill in place, never rename; callers in other packages
write against these):

```rust
// vault/plans.rs (A1)
pub fn set_attention(&self, id: GoalId, attention: Attention) -> Result<Goal>
pub fn write_plan(&self, id: GoalId, edit: PlanEdit, today: Date) -> Result<Goal>
pub fn set_plan_facts(&self, id: GoalId, facts: Vec<FactEdit>, reason: &str, today: Date) -> Result<Goal>
pub fn set_planned_through(&self, id: GoalId, through: Option<Date>) -> Result<Goal>
pub fn add_goal_review(&self, id: GoalId, review: GoalReview) -> Result<Goal>   // existing
pub fn goal_progress(&self, id: GoalId, today: Date) -> Result<GoalProgress>     // existing
pub fn plan_sessions(&self, id: GoalId, plan: SessionPlan, today: Date) -> Result<PlannedSessions>
pub fn goals_digest(&self, today: Date) -> Result<Vec<String>>
pub fn write_plan_placeholders(&self, today: Date) -> Result<usize>
// vault/migrate_goals.rs (A1)
pub fn migrate_goals_and_plans(&self) -> Result<usize>
// vault/trackers.rs (A1)
pub fn goal_targets_progress(&self, goals: &[Goal], today: Date) -> Result<Vec<TargetLine>>
// vault/tasks.rs (A2)
pub fn save_task_by_owner(&self, task: &Task) -> Result<()>
pub fn save_tasks_by_owner(&self, tasks: &[Task]) -> Result<()>
pub fn save_block_by_owner(&self, block: &TimeBlock) -> Result<()>
// vault/sessions.rs (A2)
pub fn match_sessions(&self, from: Date, to: Date) -> Result<usize>
pub fn record_session(&self, id: TaskId, effort: Option<u8>, felt: &str) -> Result<Task>
pub fn unlink_session(&self, id: TaskId) -> Result<Task>
// recurrence.rs (A2)
impl Recurrence { pub fn next_after(&self, seed: Date, after: Date) -> Option<Date> }
// vault/experiments.rs (A5)
pub fn start_experiment(&self, goal: GoalId, draft: ExperimentDraft, today: Date) -> Result<Experiment>
pub fn update_experiment(&self, goal: GoalId, experiment: &str, change: ExperimentUpdate) -> Result<Experiment>
pub fn experiments(&self) -> Result<Vec<ExperimentRow>>
pub fn experiment_numbers(&self, goal: GoalId, experiment: &str, today: Date) -> Result<ExperimentNumbers>
pub fn advance_experiments(&self, today: Date) -> Result<usize>
// vault/health/care.rs (A5)
pub fn apply_dose_steps(&self, today: Date) -> Result<usize>
```

`PlanEdit`, `FactEdit`, `SessionPlan`, `PlannedSession` and `PlannedSessions`
are in `plan.rs`. The old drive methods (`drive_goal`, `update_drive`,
`write_goal_plan`, `driven_goals_digest`, `target_progress`) are still there
so the tree compiles; A1 removes them, and A3/A4/A6 stop calling them.
A5 adds the `match_sessions` calls in `vault/health/data.rs`.

## 7. Supervisor integration
1. Merge every agent's output, then apply the "Needs outside my files" notes.
2. `cargo check --profile checked --workspace --all-targets` and fix.
3. Regenerate: the schema (`UPDATE_SCHEMA=1`), surfaces (`UPDATE_SURFACE=1` for
   surface, wire_names, mcp, change_events, frozen_vault goldens) and
   `npm --prefix ui run gen:api`. Read every diff.
4. Tests by crate inside `scripts/test.sh`: jatayu-core, jatayu-vault,
   jatayu-service, jatayu-store-sqlite, jatayu-transfer, and jatayu-core
   `--features schema --test schema`.
5. Then `npm --prefix ui run check`, and a headless-browser look at the goal
   page, the Plan and Experiments tabs, Today with a session, and the
   medication taper.
6. Then `/ship`.

## 8. Later (not in this change)
- A target on a PR metric (best of a period), and a derived metric over
  session effort.
- Replacing `BlockSeries` rows and Keep-in-touch cadences with `Repeat`.
- Sharing a plan with a coach or partner.
- Spaced review for students, readiness-based adjustment, season dials.
