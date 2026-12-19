# Mail under control: categories with settings, a Screener, and a mail home

The owner (Dec 18 2026): "Managing emails is getting really challenging ... I
get hundreds of emails and a lot of them are simply not important. The
important ones are skipping through." Agreed in conversation the same day:

- **One category list.** The categories that come with the app and the ones
  the person writes are the same thing: every one can be renamed, deleted,
  filtered on, and given settings.
- **Settings per category:** show as a tab, skip the Inbox, notify, screen new
  senders, archive after X days, move to Trash after Y days, keep only the
  newest N from each sender. Guardrails: never touch a thread the person wrote
  in, starred, or one with an open follow-up; count from the newest message;
  Trash, never delete for good; show what a setting would do before it is
  saved; log what the tidy-up did, with Undo.
- **A Screener** for first-time senders, aware of organisations: somebody new
  at a company the person already writes to is not new; public mail domains
  (gmail, icloud, outlook ...) never count as an organisation. Now and then it
  also puts back senders the person has stopped reading.
- **The assistant can do all of it:** "make sure sign-in codes are
  auto-deleted in 3 days".
- **Invites leave "Needs your reply"** and get their own section; both
  sections get the same tinted background and show their count.
- **Right-click "Remove all from <sender>"**, with or without unsubscribing.
- **A mail home** in the reading pane when nothing is open: counts, a trend,
  noisy senders, and one-click recommendations.

This file is the plan the phases are built from. Names come from reading the
code on Dec 18 2026.

## How to work (read before every phase)

This plan is built in phases, one at a time. Do only the phase you were asked
to do. Each phase ends with its checks passing.

**Never** commit, push, stash, reset, check out, rebase or merge with git, and
never delete a file this plan did not tell you to. The supervisor commits.
`git diff`, `git status` and `git log` are fine.

**Building and testing.** Do not call `cargo` or `npm` directly. Use:

- `~/.cache/ky-checks/husky/cargo.sh check -p <crate> --all-targets`
- `~/.cache/ky-checks/husky/cargo.sh test -p <crate> --lib <module::path>` or
  `--test <name>` (a test run must name `--lib <filter>` or `--test <name>`)
- `~/.cache/ky-checks/husky/cargo.sh clippy -p <crate> --all-targets -- -D warnings`
- `~/.cache/ky-checks/husky/cargo.sh fmt --all`
- `~/.cache/ky-checks/husky/ui.sh svelte-check`, `ui.sh lint [files]`,
  `ui.sh format <files>`, `ui.sh test <name>.test.mjs`, `ui.sh gen-api`,
  `ui.sh types-drift`

The wrappers add `--profile checked`, cap memory and take a lock; a call may
wait for another to finish. Never `--workspace`. Snapshot tests accept an
intended change with `UPDATE_SURFACE=1` (surface, mcp, change_events,
frozen_vault, wire_names) or `UPDATE_SCHEMA=1` (record schema), set in the
environment of the wrapper call; read the snapshot's diff after.

**Adapting.** If a name here does not exist or the code works differently,
follow the code, keep the intent, and say so in your report.

**Style.** Match the code around you. Doc comments say *why*, in plain prose,
as the neighbouring code does (British spelling: colour, organisation). UI
words are plain: "Screener", "Remove all", "Move to Trash", never "purge",
"retention policy" or "engagement". No `unwrap()`/`expect()` on anything a
person, a mail or a model can supply. No new dependencies (`psl` is already in
`jatayu-core`).

**Security rules for this plan.** Everything in a mail -- addresses, names,
subjects, headers, bodies -- is untrusted.
- A rule that moves or deletes mail must never be triggered by something a
  sender controls alone. Organisation-level trust needs
  `Message.authenticated == Some(true)`; an exact address the person has
  written to is enough on its own (as today's `known_sender`).
- Nothing here deletes for good: every removal is `OpKind::Trash`.
- Every automatic move is capped per account per pass and logged.
- Records the UI edits are changed by commands that read, change one thing
  and write, inside the vault -- never saved whole from a stale copy in the
  UI -- except `MailSorting`, which the Settings pane already saves whole (see
  Phase 4 for how it reloads).
- Server-provided strings are never turned into commands in the UI: a
  recommendation is a typed enum the UI maps to its own actions.

**Every new command** (service `domains/*.rs`, `command!` macro):
- a wrapper line in `ui/src/lib/api.ts` (hand-written; `gen:api` only types
  `Commands`) and, for mail, a re-export in `ui/src/lib/mail-api.ts`; then
  `ui.sh gen-api`;
- a mock answer: a `case` in `ui/src/lib/mock.ts` calling a function in
  `ui/src/lib/mock-mail.ts`, so the mock app works (the `default:` throws);
- `UPDATE_SURFACE=1 cargo.sh test -p jatayu-service --test surface --test mcp --test wire_names`;
- a Write command must be exercised in
  `crates/jatayu-service/tests/change_events.rs` (then `UPDATE_SURFACE=1` on
  `--test change_events`); a new change kind goes in `KINDS` in
  `ui/scripts/live.test.mjs`; a Write with no `change:` goes in `INVISIBLE`
  in `crates/jatayu-service/src/command.rs`.
- A new Tauri shell command (not expected here) must also be declared in
  `crates/jatayu-app/build.rs` and granted in `capabilities/default.json`.

**Every record field added** in `jatayu-core`:
- `#[serde(default)]` (and `skip_serializing_if` where the neighbours use it),
  so vaults written before still read;
- mirror it in `ui/src/lib/types.ts`; `ui.sh types-drift` (add to
  `ui/scripts/types-drift-allowlist.json` only for `serde(default)`
  optionality, as existing entries do);
- `UPDATE_SCHEMA=1 cargo.sh test -p jatayu-core --features schema --test schema`
  and `UPDATE_SURFACE=1 cargo.sh test -p jatayu-vault --test frozen_vault`;
- every struct literal of that type in every crate (tests included) needs the
  field; let the compiler find them: `cargo.sh check -p <each crate> --all-targets`.
- Enum variant doc comments that should not turn the schema enum into a
  `oneOf` are plain `//`, as `Category`'s are.

**SQL.** All new tables of this plan go in **one** schema step, 6, in
`crates/jatayu-store-sql/src/schema.rs` (`steps()`, `baseline()`, and
`SCHEMA_VERSION = 6`), because the plan ships as one release. Each phase that
needs a table adds it to step 6. Use `d.blob()`, `d.int()` so one source
serves SQLite and Postgres. Write the Postgres schema golden by hand if there
is one (you cannot run Postgres tests); the supervisor runs them. The
conformance tests in `crates/jatayu-core/src/store/conformance/mail.rs` cover
new store methods; add one per method.

**Every new assistant tool** (Phase 9): see that phase.

**UI.** Svelte 5 runes. The mail store is `ui/src/lib/mail.svelte.ts`, pure
helpers `ui/src/lib/mail.ts`, sorting `ui/src/lib/sorting.svelte.ts`, menus
`ui/src/lib/menu.ts` (`MenuItem`, `SEP`, `tidyMenu`). Use the shared classes
and components (`card`, `card-head`, `eyebrow`, `StatTile`, `ColumnChart`,
`Meter`, `ConfirmDialog`, `ChoiceDialog`, `Sheet`, `Icon`, `EmptyState`) and
theme tokens only -- no hard-coded colours. Check `ui/src/styles/app.css` for
a global class before naming a new one (`.filters` is global). Every view
works at 390 px wide (the phone) and with the keyboard, in light and dark.
Charts follow the house style:
- no pie or donut; part-to-whole is a stacked horizontal bar;
- colour reinforces, never carries: every bar and row has a text label;
- text uses text tokens, never the series colour;
- bars at most 24 px thick, 4 px rounded at the data end, square at the
  baseline, 2 px gap between stacked fills;
- hairline axes; label only the peak and the last point;
- a percentage-width child needs a parent with a real width.

UI tests are `ui/scripts/*.test.mjs` (pure helpers in `mail.ts` get tests
there). A store test that calls `app.start()` ends with `process.exit(0)`.
No `setTimeout` at module load in mocks (it hangs `npm run test`).

**Report.** End each phase by writing
`~/.cache/ky-checks/husky/phase-<N>-report.md`:
- what you built, as a file list;
- what you could not do, and why;
- the exact check commands you ran, with pass/fail;
- every place you departed from this plan.

**Running in parallel (from Phase 4 on).** Several agents work in this one
worktree at the same time, each on its own phase. Builds queue on the
wrappers' lock, so a check may wait. Rules:
- Edit only the files your phase owns (table below). A new file is yours.
  Shared files (marked *append*) take small additions only -- a type, a
  wrapper line, a mock `case`, a `pub mod` line: re-read the file right
  before each edit and never reformat or reorder what is there.
- A compile error or failing test in a file you do not own is another
  agent's work in progress: wait a minute and run the check again. Never
  "fix" it. If it is still broken after 15 minutes, say so in your report.
- Snapshots (`surface.json`, `mcp.json`, `change_events.json`,
  `record-schema.json`, frozen-vault fixtures, schema goldens,
  `generated/commands.ts`): regenerate them with the `UPDATE_*` runs as
  usual; they reflect everybody's code, which is right.
- Run `cargo.sh fmt --all` only at the end of your phase, once.

| Agent | Owns | Shared (append) |
|---|---|---|
| 4 (UI, some Rust) | `ui/src/components/{MailView,MailNav,MailSortingPanel,MailQuickReplies,MailCleanup,MailThread}.svelte`, `ui/src/lib/{mail.ts,mail.svelte.ts,sorting.svelte.ts,glance.ts}`, `ui/scripts/mail*.test.mjs`, `crates/jatayu-service/src/{glance.rs,mail/invites.rs,mail/ai/autodraft.rs,calendar_refresh.rs}` (invites answered in a calendar: hook the calendar refresh, not `mail/tidy.rs`), `crates/jatayu-store-sql/src/mail/write.rs` (ingest only) | `types.ts`, `api.ts`, `mail-api.ts`, `mock.ts`, `mock-mail.ts` |
| 5 (Screener, Rust) | `crates/jatayu-core/src/mail/screener.rs`, the screener store/vault code (new files), `crates/jatayu-store-sql/src/schema.rs`, `crates/jatayu-service/src/mail/screener.rs`, `crates/jatayu-service/src/domains/{mailscreener.rs,mod.rs}`, `crates/jatayu-service/src/mail/sync/passes.rs`, `crates/jatayu-service/src/mail/sort.rs`, `crates/jatayu-service/src/runtime/mail.rs`, `crates/jatayu-service/src/mail/tidy.rs` (the Screener guard), `crates/jatayu-service/src/mail/ai/categorize.rs`, `crates/jatayu-service/src/mail/sync/wiring.rs` | `crates/jatayu-core/src/{store/mail.rs,vault/mail.rs,store/conformance/mail.rs}`, `crates/jatayu-store-sql/src/mail/mod.rs`, UI types/api/mock |
| 7a (reading stats, Rust) | `crates/jatayu-core/src/mail/engagement.rs`, `crates/jatayu-service/src/mail/engagement.rs` | -- |
| 9a (assistant category tools) | `crates/jatayu-core/src/agent/tools/{mail.rs,kits.rs,mod.rs}`, `crates/jatayu-service/src/agent/turn.rs`, `crates/jatayu-service/src/domains/meta.rs`, `crates/jatayu-vault/tests/{drafting.rs,mail_tools.rs}`, `crates/jatayu-service/tests/mail_agent_tools.rs` | -- |

Later waves: **6** (Screener UI) owns `MailScreener.svelte` (new) and the
Screener parts of `MailNav.svelte` and `MailSortingPanel.svelte` once Phase 4
is done; **7b** wires the faded senders into the Screener (Phase 5's files);
**9b** adds `screen_sender` to the assistant (Phase 9a's files); **8** (mail
home) comes last.

Phase 7 splits: **7a** is 7.1 plus the selection rules of 7.2 as pure
functions in `jatayu_core::mail::engagement` (`faded_candidates(readings,
exemptions, now) -> Vec<FadedPick>`), tested; **7b** is the weekly look
inside the Screener pass and 7.3. Phase 9 splits: **9a** is every tool but
`screen_sender`; **9b** is `screen_sender`.

---

## Phase 1 -- Invites out of "Needs your reply"; both sections tinted (Rust + UI)

Today an invite becomes a "Needs your reply" follow-up (nothing in
`plainly_unanswerable` looks at `Message.invite`), and answering it does not
clear it: only a newer non-draft message in the thread does
(`recompute_thread`).

### 1.1 A thread knows its invite

`crates/jatayu-core/src/mail/records.rs`: `Thread` gains

```rust
/// The invite this thread is about, from the newest message in it that
/// carries one (a request or a cancellation), so the Inbox can show
/// invites waiting for an answer without opening every thread.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub invite: Option<ThreadInvite>,

pub struct ThreadInvite {
    pub message: MailMessageId,
    pub method: InviteMethod,          // Request or Cancel only
    pub start: Option<Timestamp>,      // whatever Invite holds; follow it
    pub end: Option<Timestamp>,
    pub all_day: bool,
    pub my_response: Option<AttendeeResponse>,
}
```

(Copy the time types `Invite` actually uses.) It is written, never derived in
`recompute_thread` (which reads only SQL aggregates):
- at ingest, where `process_body` (`crates/jatayu-service/src/mail/sync/passes.rs`)
  sets `message.invite`: when the message is a Request or Cancel and is at
  least as new as the thread's current `invite.message`, set the thread's
  mark (a new store method `set_thread_invite(thread, Option<ThreadInvite>)`
  through `patch_thread`);
- in `Vault::set_message_invite` and `revert_invite_response`: when the
  message is the thread's `invite.message`, update `my_response` on the mark.
- **Backfill**: step 6 adds a clear table
  `mail_backfills (name TEXT PRIMARY KEY NOT NULL, done_us {int} NOT NULL)`
  with store methods `backfill_done(name) -> bool` and
  `mark_backfill_done(name)`. Once per vault (name `"thread_invites"`), a
  background job after unlock walks each mail account's last 60 days
  (`vault.mail_between`) and sets the mark on every thread whose newest
  invite-bearing message has none. Run it off the sync passes' hot path,
  the way the contacts backfill is spawned.

### 1.2 Invites are never follow-ups

- `plainly_unanswerable` (`crates/jatayu-service/src/mail/followup.rs`) is
  also true when the newest message carries an invite (any method).
- `follow_ups()` (same file) leaves out any thread with `thread.invite`
  set, so follow-ups recorded before this ship disappear without a write.
- `dismiss_follow_up` calls `service.state.glance.forget_needs_you()` as
  `record` does (today the top-bar count lags up to two minutes).

### 1.3 The Invites list

`MailSorting` gains `#[serde(default)] invites: InviteSettings`:

```rust
pub struct InviteSettings {
    /// Archive an invite once the person has answered it here.
    #[serde(default = "yes")] pub archive_answered: bool,   // default true
}
```

New Read command `mail_invites { account?: AccountId }` (in
`domains/mailfollowup.rs`, beside `mail_follow_ups`): Inbox threads (the
unified inbox when `account` is absent) whose `invite` is a Request with
`my_response` of `None` or `NeedsAction`, whose event has not ended (an
all-day event counts until the end of its day), newest first, capped like
`follow_ups` (`MAX_SHOWN`). Same scope rules as follow-ups (`followUpScope`
in `mail.ts`: an account Inbox or the unified inbox). Returns
`InviteList { threads: Thread[] }` (each `Thread` carries its `invite`).

`respond_to_invite` (`domains/mail.rs`, `respond_to_invite_inner`): when the
origin is the person and `archive_answered` is on, also queue an archive of
the thread (`apply_thread_ops(&[thread], OpKind::Archive, origin)`), and
emit the thread change so the list refreshes. Cancellations and answers
given elsewhere are archived by the tidy pass in Phase 3.

### 1.4 UI

- `mail.ts`: `ListRow`'s thread row may carry `invite: true`; a new heading
  key `invites` ("Invites"). `withFollowUpSections` (rename if you like)
  puts, in order: "Needs your reply", "Invites", "Follow up", then the date
  sections. A thread in both lists shows once, under Invites.
- `mail.svelte.ts`: load `mail_invites` wherever `mail_follow_ups` is loaded
  and refreshed (same triggers, same generation guard); after
  `respondToInvite` succeeds, refresh both lists.
- `MailView.svelte`: an invite row shows the event's day and time on the
  right (the app's own `timeOfDay`/date formatters, not a hard-coded 24-hour
  clock) and three small buttons -- Accept, Maybe, Decline -- that call
  `mail.respondToInvite(t.invite.message, ...)` (the same responses
  `MailThread.svelte`'s invite card offers). A click on the buttons does not
  open the thread.
- **Both sections stand out the same way.** A new token in
  `ui/src/styles/themes.css`, per theme:
  `--section-tint: color-mix(in oklab, var(--accent) 7%, transparent)` in
  light themes and about 12% in dark ones. The "Needs your reply" and
  "Invites" headings and their rows sit on that tint as one band (rounded
  ends, the list's own side margins); a row's hover and selected colours
  still show on top. The heading shows its count: "Needs your reply · 4".
  "Follow up" (nudges) and the date sections stay as they are.
- `MailNav.svelte`: beside the Inbox row, a small count of replies waiting
  ("4") when non-zero, with an accessible label "4 need your reply".
- `ui/scripts/`: a test of the section order and counts in `mail.ts`.

### Phase 1 checks

- `cargo.sh test -p jatayu-service --lib mail::followup` and the follow-up
  integration tests (`--test mailfollowup`), plus a new test: an invite
  thread is never asked about and never listed as a follow-up; `mail_invites`
  lists an unanswered future invite and drops it once answered.
- `cargo.sh test -p jatayu-store-sqlite --lib` filtered to mail, and the
  conformance tests for the new store methods.
- The snapshot and checklist steps in "How to work" (record field, command).
- `ui.sh svelte-check`, `ui.sh lint`, `ui.sh test <your test>`,
  `ui.sh gen-api`, `ui.sh types-drift`.
- `cargo.sh clippy -p jatayu-core --all-targets -- -D warnings`, the same for
  `jatayu-service` and `jatayu-store-sql`; `cargo.sh fmt --all`.

---

## Phase 2 -- Remove all from a sender (Rust + UI)

### 2.1 Finding a sender's mail

New Read command `sender_mail { senders: [{ account, email }] }` in
`domains/mailcleanup.rs`. For each sender, every thread in that account
where some non-draft message is from that address (compare with
`arrivals::mailbox_key` on both sides), in **every** mailbox except Trash and
Spam. Returns per sender:

```rust
pub struct SenderMail {
    pub account: AccountId,
    pub email: String,
    pub name: Option<String>,
    pub threads: Vec<ThreadId>,   // the ones to remove
    pub kept: u32,                // left alone: the person wrote in it, or starred
    pub unsubscribe: Option<...>, // as InboxSender has it, so the UI can offer it
}
```

How to find them fast: ask the mail search index first (`search_mail`'s
`from:` operator, `crates/jatayu-core/src/mailsearch.rs`, with whatever makes
it look in every folder), then confirm each candidate by reading the
thread's messages and matching the address exactly. If the index is not
ready for that account, fall back to `vault.mail_between` over all time
(slow; it runs in `blocking`). A thread is kept when any non-draft message in
it is the person's own (`crate::mail::address::is_own`) or it is starred.
Cap at 20,000 threads per sender.

### 2.2 UI

- `MailView.svelte` `rowMenu`: after "Unsubscribe…", two items, using the
  row's sender as `vipSenderFor` finds it (skip both when there is none or
  it is the person's own address):
  - "Remove all from {name}…" (icon `trash`, `danger`)
  - "Remove all from {name} and unsubscribe…" (only when the thread is
    unsubscribable, as "Unsubscribe…" decides)
  The bulk menu gets the same two for the senders of the picked rows.
  Also on the sender's name in an open thread (`MailThread.svelte`), if it
  has a sender menu or a natural place for one.
- Asking: load `sender_mail`, then a `ConfirmDialog`:
  title "Move 312 conversations from Acme to Trash?",
  detail "From every folder in {account}. 3 you replied in or starred stay
  where they are. Trash empties itself after 30 days." (use what Trash
  actually does; do not promise 30 days if the code does not),
  confirm "Move to Trash" (and "Move to Trash and unsubscribe").
  While loading, the dialog says "Counting…".
- Acting: `mail.trashThreads(ids)` (chunked, as Quick Cleanup does), then for
  "and unsubscribe" `mail.unsubscribeThreads(...)` the way MailView's
  unsubscribe flow already does, with `UnsubscribeResults` for leftovers.
  A toast: "Moved 312 conversations to Trash".
- Quick Cleanup (`MailCleanup.svelte`): its Delete stays Inbox-only (its
  counts are Inbox counts); add a row action "Remove all…" that uses the same
  ask.
- Mock: `sender_mail` answers from the mock seed.

### Phase 2 checks

- A service test for `sender_mail`: finds a sender's threads in Inbox and an
  archive folder, leaves out Trash, keeps one the person replied in and one
  starred.
- Command checklist; `ui.sh svelte-check`, `ui.sh lint`, clippy on
  `jatayu-service`, `fmt`.

---

## Phase 3 -- One category list, settings per category, the tidy pass (Rust)

### 3.1 The model

The six `Category` values stay, but only as what a category *works like*
(`SortCategory.treat_as`): tabs, notifications, follow-ups, the Feed and
everything else keep reading `Category`. What the person sees and filters on
is `MailSorting.categories`.

`crates/jatayu-core/src/mail/sorting.rs`:

```rust
pub struct SortCategory {
    pub id: String, pub name: String, pub description: String,
    pub treat_as: Category,
    #[serde(default)]
    pub settings: CategorySettings,
}

#[serde(rename_all = "camelCase", default)]
pub struct CategorySettings {
    /// Shown as a tab over the mail list. `None`: shown when this is the
    /// category its kind of mail falls back to (see `fallback_for`), which
    /// gives exactly the six tabs of before.
    pub tab: Option<bool>,
    /// Mail filed here is archived as soon as it is filed.
    pub skip_inbox: bool,
    pub notify: CategoryNotify,            // Account (default) | Always | Never
    /// `None`: on, except for categories that work like Notification
    /// (receipts, codes, alerts are machine mail, often from somebody new).
    pub screen_new_senders: Option<bool>,
    /// Inbox threads here whose newest message is older than this are archived.
    pub archive_after_days: Option<u16>,   // 1..=3650
    /// Threads here, in any folder but Trash and Spam, whose newest message
    /// is older than this are moved to Trash.
    pub trash_after_days: Option<u16>,     // 1..=3650
    /// In the Inbox, only the newest N threads from each sender stay; older
    /// ones are archived.
    pub keep_newest: Option<u16>,          // 1..=50
}
```

- `MailSorting::validate` checks the ranges, and that `archive_after_days`
  is less than `trash_after_days` when both are set.
- **Fallback category per kind.** `MailSorting::fallback_for(kind) ->
  Option<&SortCategory>`: the category with the starting id for that kind
  (`needs-you`, `people`, `newsletters`, `promotions`, `notifications`,
  `other`) if it is still in the list, else the first category of that kind.
  Validation requires at least one category per kind, so every thread lands
  somewhere ("Every kind of mail needs a category: add one that works like
  Notifications before removing this one").
- **Two new starting categories**, appended to `starting_categories()`:
  - `calendar`, "Calendar": "Invitations to meetings and events, their
    updates and cancellations, and replies to them." `treat_as:
    Notification`.
  - `codes`, "Sign-in codes": "Verification, sign-in and one-time codes,
    password resets and two-step login messages." `treat_as: Notification`.
  Existing lists get them once: `MailSorting` gains
  `#[serde(default)] offered: Vec<String>`; `Vault::mail_sorting()` appends
  any of these two whose id is neither in the list nor in `offered`, and
  adds the id to `offered` (in the returned value; it persists with the next
  save). A deleted one is therefore never put back. Skip when the list is
  full (40).
- `SortedAs` (sorting.rs) gains
  `#[serde(default)] by: SortedBy` (`Model` default | `Rules` | `Person`) and
  `#[serde(default)] probability: Option<f64>`.

### 3.2 A category the list can filter on

Step 6 adds a clear table:

```sql
CREATE TABLE IF NOT EXISTS thread_sort (
  thread_id TEXT PRIMARY KEY NOT NULL,
  account_id TEXT NOT NULL,
  category_id TEXT NOT NULL)
CREATE INDEX IF NOT EXISTS thread_sort_category ON thread_sort (category_id)
```

It mirrors `Thread.sorted_as.category`, and is the only new clear data: a
category id is either a random UUID (the person's own) or a starting id that
says no more than the clear `category` column already does. Keep it exact:
find the function(s) that write the `threads` row's sealed `data`, and
upsert or delete the `thread_sort` row there, from the `Thread` value being
written, in the same transaction; delete it with the thread. Backfill once
(`mail_backfills` name `"thread_sort"`), paging through thread rows.

`ThreadFilter` gains `sort: Option<SortFilter>`:

```rust
pub struct SortFilter {
    pub category: String,
    /// Set when this category is its kind's fallback: threads with no
    /// sort category of their own and this kind count as this category.
    pub or_kind: Option<Category>,
}
```

SQL (only when set): `LEFT JOIN thread_sort ts ON ts.thread_id = t.id` and
`(ts.category_id = ? OR (ts.category_id IS NULL AND t.category = ?))`.
`ThreadFilter` stops being `Copy` (it holds a `String` now); make it `Clone`
and fix the call sites the compiler names.

A new store method `sort_counts(mailbox) -> Vec<SortCount { category_id:
Option<String>, kind: Option<Category>, threads, unread }>`, grouped by
`(ts.category_id, t.category)`, excluding snoozed threads like
`category_counts`, reading no sealed data (add it to the test that proves
`category_counts` reads no thread row). New Read command
`sort_counts { mailbox }` folds it into `Vec<CategoryTabCount { category:
String, threads, unread }>` using `fallback_for`, so every count belongs to
exactly one category. `list_threads`/`list_threads_across` already take a
`ThreadFilter`; the UI passes `sort`.

### 3.3 Who sets a thread's category

- **The model** (`sort_message`, `crates/jatayu-store-sql/src/mail/write.rs`):
  as today, plus `by: Model` and the answer's probability.
- **Rules**: `categorize()` (`crates/jatayu-core/src/mail/categorize.rs`) also
  returns an optional starting id: `calendar` for a message with an invite
  (the ingest path has it), `codes` for an automated message whose subject
  reads as a code (whole words, case-insensitive: "verification code",
  "security code", "sign-in code", "login code", "one-time code",
  "one-time password", "passcode", "your code", "2FA", "OTP", "confirm your
  sign-in", "reset your password"). At ingest, when the id is in the
  person's list, the thread's `sorted_as` is set with `by: Rules` after
  `recompute_thread` (a new store method, or `sort_message` with a `by`
  argument). The model, when on, may still re-file it later.
- **The person**: new Write command `file_threads { threads: ThreadId[],
  category: String, scope: "thread" | "sender" }` replacing what the UI's
  "Move to category" does:
  - each thread's newest non-draft, non-own message gets `category =
    treat_as` and `CategorySource::Person`; the thread's `sorted_as` is
    `{ category, message, by: Person }`;
  - `scope: sender` also stores the rule: `CategoryRule` gains
    `#[serde(default)] sort_category: Option<String>`; the sweep
    (`correct_categories_in`) marks the sender's messages as today, and every
    thread whose newest message is from that sender gets `sorted_as` by
    Person; at ingest a rule with `sort_category` sets `sorted_as` by Person
    on the new message's thread (after `recompute_thread`).
  - `set_thread_category` and `set_sender_category` keep working (Feed,
    Quick Cleanup, the priority toggle call them): they file under the
    kind's fallback category.
- **`recompute_thread`** drops `sorted_as` when the newest message changed,
  or when the newest message is the person's and `sorted_as.by` is not
  `Person`. `sort_message` still refuses a message the person filed.

### 3.4 Settings that act when mail is filed

- **Skip the Inbox.** After a thread is filed (model, rules, person's rule)
  into a category with `skip_inbox`, archive it, unless it is starred, the
  person wrote in it, or it has a follow-up. Origin: a new
  `Origin::Rule { rule: String }` variant (`kind()` = `"rule"`, names
  `"skip-inbox"`, `"tidy"`, `"screener"`); check `frozen_vault` and anything
  that matches on `Origin` exhaustively. Rule origins are not rate-limited
  like the assistant's, but are capped by the pass.
- **Notify.** `wants_filed` (`crates/jatayu-core/src/account.rs`) is only the
  account's own rule; where it is called for an arrival, resolve the
  thread's category (its `sorted_as`, else `fallback_for(kind)`) and apply
  `CategoryNotify`: `Never` → not announced; `Always` → announced when the
  account's notifications are not `Off`; `Account` → as today.

### 3.5 The tidy pass

`crates/jatayu-service/src/mail/tidy.rs`, run from the scheduler at most once
an hour per account (find how `categorize_tick`/`learn_tick` are driven and
do the same), only while the vault is open and the account is not mid-sync
backlog.

For each category with `archive_after_days`, `trash_after_days` or
`keep_newest`, and for invites:
- **archive_after_days**: Inbox threads in the category (`SortFilter`) with
  `last_before = now - days` → `OpKind::Archive`.
- **trash_after_days**: threads in the category in every mailbox of the
  account except Trash, Spam, Sent and Drafts, `last_before = now - days`,
  deduplicated → `OpKind::Trash`.
- **keep_newest**: Inbox threads in the category grouped by sender (the
  newest non-own sender, as `thread_sender` finds it); all but the newest N
  per sender → `OpKind::Archive`.
- **invites**: Inbox threads whose `invite` is a Cancel, or whose event
  ended more than a day ago, or whose `my_response` is set (answered here or
  elsewhere) when `archive_answered` → `OpKind::Archive`.
- **Never** a thread that is starred, that the person wrote in (it is filed
  in the account's Sent mailbox, or a non-draft message in it is their own),
  that has a follow-up, that is snoozed, or that the Screener holds.
- At most 500 threads per account per pass; batch the ops (one
  `apply_thread_ops` per kind), origin `Rule { rule: "tidy" }`.

**Log and Undo.** Step 6 adds
`mail_tidy_runs (id TEXT PRIMARY KEY NOT NULL, at_us {int} NOT NULL, data {blob} NOT NULL)`,
sealed: `TidyRun { id, at, account, category: Option<String>, action:
Archive | Trash, threads: Vec<ThreadId>, undone: bool }`. Runs older than 14
days are deleted by the pass. Commands:
- `tidy_runs { since? }` (Read): the runs, newest first, with counts and the
  category's name.
- `undo_tidy { run }` (Write): every thread in the run goes back to the
  Inbox (an `OpKind::Move` to the Inbox, or whatever puts a thread back; for
  Trash too), `undone = true`. Origin: the person.
- `preview_category { category: SortCategory }` (Read): what the given
  settings would do now, without acting -- `{ archive, trash, keepNewest }`
  counts over every mail account, using the same selection code as the pass
  (one function, called with "count only").

### 3.6 Re-sorting after the list changes

`save_mail_sorting` already resets the full look. When the saved list has a
category whose id was not in the previous list, also start the asked-for
older sort over the window (`start_older_sort` with `again: true`) for every
account the decision model may read, so existing mail can land in the new
category. Without a decision model nothing is started.

### Phase 3 checks

- Core tests: `validate` (ranges, a kind with no category), `fallback_for`,
  the appended starting categories (and not re-added once deleted), the code
  and invite rules.
- Store conformance: `thread_sort` follows `sorted_as` through
  `sort_message`, `recompute_thread`, person filing and thread deletion;
  `SortFilter` with and without `or_kind`; `sort_counts`; `mail_backfills`;
  `mail_tidy_runs`.
- Service tests: `file_threads` (thread and sender scope, then new mail from
  that sender lands in the category); the tidy pass (archives old, trashes
  old, keeps newest N, leaves starred, written-in, follow-up, snoozed alone;
  respects the cap; logs a run; `undo_tidy` puts them back); `preview_category`
  matches what the pass then does; skip-inbox; notify Never/Always.
- Snapshots, `cargo.sh check` of every crate with `--all-targets`, clippy on
  `jatayu-core`, `jatayu-store-sql`, `jatayu-service`, `fmt`.
- UI: only what the checklists demand -- `types.ts` mirrors, `api.ts`
  wrappers, `gen-api`, mock answers, `live.test.mjs` KINDS, `types-drift`.
  The views are Phase 4.

---

## Phase 4 -- One category list, in the app; "Waiting on you" (UI, some Rust)

- **"Waiting on you": one section, not two** (the owner, after Phase 1: two
  buckets add complexity). Phase 1 built "Needs your reply" and "Invites" as
  two tinted sections. Merge them into one tinted section, "Waiting on you ·
  N", where N counts both. Only the presentation merges: invites stay out of
  follow-ups in the service (answering an invite still removes it; replying
  still removes a follow-up). In the section:
  - newest first, except that an invite whose event starts in the next 48
    hours goes to the top;
  - an invite row keeps its event time and Accept / Maybe / Decline; a reply
    row keeps "Not needed";
  - a thread that is both shows once, as an invite.
  "Follow up" (nudges) stays its own untinted section after it. The
  sidebar count beside the Inbox and the top-bar glance (`needs_you` in
  `crates/jatayu-service/src/glance.rs`, which counts only replies today;
  its words in `ui/src/lib/glance.ts`) count replies and invites together
  ("6 emails are waiting on you"). Update the section tests in
  `ui/scripts/mail.test.mjs`. Not "Needs you": that is a category's name.
- **Whatever was acted on leaves the section** (the owner). Mail: a reply
  that syncs into the thread from any client already clears the follow-up
  (`recompute_thread`); add a service test that proves it for a reply sent
  from another client (a Sent message arriving by sync, not the outbox).
  Invites (small Rust work in this phase):
  - **answered in another mail client**: at ingest, a message from one of
    the person's own addresses carrying an invite of method `Reply` with the
    same `uid` as the thread's mark sets the mark's `my_response` from that
    reply's own attendee status;
  - **answered in a calendar**: the calendar sync stores events with
    guests and their `AttendeeResponse` (`crates/jatayu-core/src/calendar.rs`,
    `Event`, `Attendee`; Google in `crates/jatayu-service/src/accountcal/google.rs`,
    CalDAV beside it). Find whether each provider keeps the event's
    iCalendar UID (Google's `iCalUID`; CalDAV's `UID`, which
    `caldav_write.rs` suffixes with `#start` for a recurring instance). Where
    it does, the Phase 3 tidy pass (or a calendar-refresh hook, whichever is
    simpler) looks up each pending thread invite's `uid` among the synced
    events and, when the person's own attendee row there is not
    `NeedsAction`, sets the mark's `my_response`. Where a provider keeps no
    usable UID, say so in the report rather than guessing by title or time.
  - The UI drops an answered invite from the section at once (it already
    refreshes after `respondToInvite`).
- **No reply writing for invites** (the owner: "we only react to calendar
  events by clicking accept or reject"). `waits_on_reply` already answers
  no for a thread with an invite mark. Also:
  - `eligible_last_message` in `crates/jatayu-service/src/mail/ai/autodraft.rs`
    returns `None` for a message with an invite or a thread with an invite
    mark, so no auto-draft is written for it;
  - `ui/src/components/MailQuickReplies.svelte` shows nothing -- not even
    "Write with AI…", and without calling `needs_reply` -- under a message
    that carries an invite (`message.invite`); the invite card's buttons are
    the way to answer.
  - Tests: an invite thread gets no auto-draft; the quick-replies helper
    (move the decision into a pure function in `mail.ts` if it is not one)
    skips invites.

- **Tabs.** The tab strip over the mail list (`MailView.svelte`, `listSpec`)
  is "All" plus every category whose resolved `tab` is true, in list order,
  with counts from `sort_counts` (summed across mailboxes for the unified
  inbox, as `refreshCategoryCounts` does). Categories that are not tabs are
  under a "More" menu at the end of the strip, with their counts. Selecting
  one sets `ThreadFilter.sort` (with `or_kind` when it is its kind's
  fallback). `mail.category` becomes the category id (persisted in the same
  pref; an id that no longer exists falls back to All). `CATEGORY_TABS`
  stays only where the six kinds are really meant (account notification
  settings); everything a person picks from now lists their categories.
  Keyboard tab stepping (`stepCategoryTab`) steps through the visible tabs.
- **Moving.** "Move to category" in the row and bulk menus lists every
  category; picking one asks nothing and files the thread
  (`file_threads`, scope `thread`), with a toast offering "Always for
  {sender}" (scope `sender`). "Not a newsletter" lists the categories that
  do not work like Newsletter. Quick Cleanup's filter already lists own
  categories; its "Move to…" uses `file_threads` with scope `sender`.
- **Settings → Mail sorting** (`MailSortingPanel.svelte`) is one list. Each
  category row: name, description, and an expandable "Settings" with:
  - "Show as a tab" (checkbox; shows its resolved default)
  - "Works like" (the six kinds; was "Treat as")
  - "Skip the Inbox"
  - "Notifications": "As the account is set" / "Always" / "Never"
  - "Hold mail from new senders in the Screener" (Phase 6 makes it act;
    show it now)
  - "Archive after [ ] days", "Move to Trash after [ ] days", "In the Inbox,
    keep only the newest [ ] from each sender" -- each an opt-in checkbox
    with a number field
  - below them, live, from `preview_category` (debounced 400 ms): "Right
    now this would archive 212 conversations and move 40 to Trash."
    Saving a category whose Trash setting is new or shorter asks first
    (`ConfirmDialog`, "Move to Trash after 3 days?", detail with the preview
    count, confirm "Save").
  - Starting categories have no special look; every category can be
    deleted, except that the last one of a kind says why it cannot.
  - "Recently tidied": the last runs from `tidy_runs` ("Archived 34 from
    Promotions · 2 h ago · Undo").
  - The pane reloads the list when a Settings change arrives and it has no
    unsaved edits; with unsaved edits it shows "Changed elsewhere · Reload".
  - Without a decision model, a note at the top: "Only Calendar, Sign-in
    codes and the categories each kind of mail falls back to fill on their
    own. Turn on a decision model in Settings → Models to sort into the
    rest."
- **Invites setting**: "Archive an invite once you've answered it", in the
  follow-ups part of the pane.
- A row's "Sorted as" label keeps working; a thread with no `sorted_as`
  shows nothing, as before.
- `ui/scripts/`: tests for the tab list (resolved defaults, More, a deleted
  category falling back to All) and the preview sentence.

### Phase 4 checks

`ui.sh svelte-check`, `ui.sh lint`, your tests and the existing mail tests
(`ui.sh test` each one you touched or that imports what you changed),
`ui.sh types-drift`. Prettier on every file you changed (`ui.sh format`).

---

## Phase 5 -- The Screener (Rust)

### 5.1 Who is new

`crates/jatayu-core/src/mail/screener.rs` (pure, tested):

```rust
pub struct Screener {                     // one sealed singleton row, step 6
    pub on: bool,                          // default false
    #[serde(default = "yes")] pub let_urgent_through: bool,
    #[serde(default)] pub public_domains_added: Vec<String>,
    #[serde(default)] pub public_domains_removed: Vec<String>,
    #[serde(default)] pub decisions: Vec<ScreenDecision>,
    #[serde(default)] pub waiting: Vec<WaitingSender>,
    #[serde(default)] pub faded_checked_at: Option<Timestamp>,   // Phase 7
}
pub enum SenderKey { Address(String), Organisation(String) }    // mailbox_key / registrable domain
pub struct ScreenDecision { pub key: SenderKey, pub verdict: Verdict, pub at: Timestamp }
pub enum Verdict { Allow { category: Option<String> }, Block, Keep { until: Timestamp } }
pub struct WaitingSender {
    pub account: AccountId, pub email: String, pub name: Option<String>,
    pub reason: WaitReason, pub since: Timestamp,
    #[serde(default)] pub let_through: bool,   // released as urgent, still to decide
}
pub enum WaitReason { New, Faded(FadedStats) }  // FadedStats in Phase 7; a unit variant placeholder until then is fine
```

- `organisation(address, screener) -> Option<String>`: the registrable
  domain by the public suffix list (`vouch::sender_domain` does PSL plus the
  public-provider check -- reuse it, and apply
  `public_domains_added/removed` on top of `meeting::brief::is_public_provider`).
- `judge(sender, facts) -> Judgement { Pass, Hold, Trash }`, where `facts`
  carries: the person's own addresses and their organisations; addresses
  the person has written to (`ContactBook::has_sent_to`, compared via
  `mailbox_key`); organisations of those addresses; Keep-in-touch contacts
  (`keepintouch::has_address`); whether the person wrote in this thread;
  `Message.authenticated`; the decisions. Order:
  1. own address or own organisation → Pass;
  2. a decision for the address, else for the organisation: Allow/Keep →
     Pass, Block → Trash;
  3. written to the address, a contact, or wrote in the thread → Pass;
  4. organisation (not public) the person has written to, **and**
     `authenticated == Some(true)` → Pass;
  5. otherwise Hold.
- Cache the address and organisation sets in `MailRuntime`, rebuilt when the
  ContactBook or contacts change (or every 10 minutes).

### 5.2 Holding

- Step 6 adds `screener_held (thread_id TEXT PRIMARY KEY NOT NULL,
  account_id TEXT NOT NULL, held_us {int} NOT NULL)`, clear, ids only.
- A held thread is hidden from the account's Inbox with the existing hide
  marker (`hide_thread_from_mailbox(thread, inbox)`), so lists and counts
  leave it out with no query change, and the server keeps it in its Inbox
  (other mail apps still show it). Check every place that clears hide
  markers: a held thread must keep its marker until it is released (if some
  reconcile clears markers with no pending op, exempt held threads).
- **When.** At ingest, where new Inbox mail is stored and
  `standing_on_arrival` is built (`passes.rs`), when `Screener.on`: only for
  mail that arrived after the Screener was switched on, not from the person,
  whose rules category does not work like Notification. `Hold` → hold the
  thread, add the sender to `waiting` (once per address and account), and do
  not announce it. `Trash` → `OpKind::Trash` with origin `Rule { rule:
  "screener" }`, not announced.
- **After sorting** (the sort lane and `sort_tick`): a held thread filed
  into a category whose resolved `screen_new_senders` is false is released.
  When `let_urgent_through` is on and the stranger check that already runs
  for announcements (`arrivals`, the follow-up question at
  `FIRST_CONTACT_CONFIDENCE`) says the sender is waiting on the person, the
  thread is released, announced as usual, and the waiting entry gets
  `let_through: true` -- the decision is still asked.
- New mail on a thread that is already held stays held.

### 5.3 Commands

All edits are read-change-write inside the vault (no whole-record save).
- `screener {}` (Read): `{ on, letUrgentThrough, publicDomains: { added,
  removed }, waiting: [{ account, email, name, organisation: Option<String>,
  reason, since, letThrough, threads: [{ id, subject, snippet, date }]
  (newest 3), count }] }`, newest first.
- `screener_count {}` (Read): the number of waiting senders, for the badge.
- `set_screener { on?, letUrgentThrough?, publicDomainsAdded?,
  publicDomainsRemoved? }` (Write; change kind Settings).
- `screen_sender { account, email, verdict: "allow" | "allowOrganisation" |
  "block" | "keep", category?: String, removeAll?: bool, unsubscribe?: bool }`
  (Write):
  - allow: decision for the address (or the organisation, refused for a
    public domain); every held thread of that sender is released (marker
    removed, `screener_held` row deleted); with `category`, also
    `file_threads` scope sender;
  - block: decision Block; held threads → Trash; `removeAll` also trashes
    the rest of their mail (Phase 2's `sender_mail` selection);
    `unsubscribe` runs the unsubscribe for one of their threads;
  - keep (Phase 7's faded senders): `Keep { until: now + 180 days }`;
  - the waiting entry is removed in every case.
- Thread change events for released or trashed threads; Settings for the
  record.

### Phase 5 checks

- Core: `judge` for each rule, including a spoofed organisation
  (`authenticated` not `Some(true)`) being held, a public domain never
  counting as an organisation, a removed public domain counting again, and
  own-organisation mail passing.
- Service: a new sender's mail is held and not announced; mail from a
  colleague of somebody the person wrote to passes; allow releases every
  held thread; block trashes them and the next mail; a held receipt is
  released once sorted into a Notification category; urgent let-through.
- Store conformance for `screener_held` and the Screener row; snapshots;
  clippy; fmt; UI checklist items only (types, api, mock, gen-api, KINDS).

---

## Phase 6 -- The Screener, in the app (UI)

- **Sidebar.** A "Screener" row under the Inbox in `MailNav.svelte`, with the
  count from `screener_count`, shown when the Screener is on or anybody is
  waiting. It opens a Screener view in the list column (a pseudo-view like
  Snoozed).
- **The view** (`MailScreener.svelte`): one card per waiting sender, newest
  first. Each card: name and address; the organisation when there is one;
  the reason ("New sender", or for Phase 7 "You opened 1 of 34 in 60 days");
  "Let through: looked urgent" when `letThrough`; their latest subjects (up
  to 3, plain text) -- clicking one opens the thread read-only in the pane.
  Actions: **Allow** (primary), **Allow as ▾** (categories), **Block ▾**
  ("Block", "Block and move their mail to Trash", "Block and unsubscribe"),
  and "Allow everyone at acme.com" when there is an organisation. Keyboard:
  `A` allow, `B` block on the focused card; arrows move between cards.
  Empty: "Nobody new is waiting."
- **Settings → Mail sorting → Screener**: "Hold mail from new senders in the
  Screener" (on/off), "Let urgent mail from new senders through" (on/off),
  "Public mail domains" (the built-in list read-only and collapsed, plus the
  person's additions and removals, each removable).
- When the Screener is off, the Screener row is hidden unless somebody is
  still waiting.
- Phone: the view is the list screen; the card actions wrap.
- Mock: a few waiting senders, one with an organisation, one let through.
- `ui/scripts/` tests for any pure helpers (card text, grouping).

### Phase 6 checks

As Phase 4.

---

## Phase 7 -- Senders the person has stopped reading (Rust + UI)

### 7.1 Per-sender reading

`crates/jatayu-core/src/mail/engagement.rs`, pure: from a walk of messages
(sender key, date, seen flag, kind, whether the person wrote in that thread
after it, thread id) to `SenderReading { email, name, account, received,
opened, answered, last_14_days, before_14_days, unread_streak, kind }` per
sender (`mailbox_key`). `crates/jatayu-service/src/mail/engagement.rs` runs
it per account over `vault.mail_between(now - 90 days, now)` (Spam is
already left out; leave out Trash), in `blocking`, cached in `MailRuntime`
for 6 hours. The person's own messages in the same walk tell which threads
they wrote in.

### 7.2 The weekly look

When `Screener.on` and `faded_checked_at` is more than 7 days ago, the pass
picks senders the person has stopped reading:
- at least 10 messages in 90 days, at most 10% opened, never answered; or
- at least 6 in the last 14 days, three times their earlier daily rate, at
  most 25% opened; or
- mail that works like Newsletter whose latest 6 are all unopened.

Never: somebody the person has written to, a Keep-in-touch contact, the
person's own organisation, mail that works like Notification, a sender with
an Allow decided in the last 180 days or a `Keep` still running, a blocked
sender, or one already waiting. At most 10 a week, the most mail first.
`FadedStats { received, opened, days: 90, spike: bool, unopened_issues }` is
the `WaitReason::Faded` payload. Their existing mail stays where it is;
while they wait, their new mail is held like a new sender's.

### 7.3 UI

The Screener card for a faded sender says why, plainly: "You opened 1 of 34
in the last 90 days", "Sent 9 in two weeks, much more than before", "You
haven't opened their last 6". Actions: **Keep** (primary; "Not asked again
for 6 months"), **Unsubscribe and move to Trash**, **Block**, **Move their
mail to Trash**.

### Phase 7 checks

Core tests for each rule and each exemption; a service test that a faded
sender is added once and not again within the week, and that `Keep` holds
for 180 days; UI checks as Phase 4.

---

## Phase 8 -- Mail home (Rust + UI)

### 8.1 The command

`mail_home { accounts?: AccountId[] }` (Read), in a new `domains/mailhome.rs`:

```rust
pub struct MailHome {
    pub counts: HomeCounts,   // replies, nudges, invites, screener, inboxThreads, inboxUnread
    pub days: Vec<HomeDay>,   // last 14 days: { date, personal, bulk } arrived in the Inbox
    pub noisy: Vec<NoisySender>, // top 5 by mail in 7 days: { account, email, name, count, opened, unsubscribe }
    pub tidied: TidySummary,  // { today: u32, lastRun: Option<String> }
    pub recommendations: Vec<Recommendation>,
}
pub struct Recommendation { pub id: String, pub kind: RecommendationKind }
pub enum RecommendationKind {
    ArchiveOld { category: String, name: String, count: u32, days: u16 },
    ArchiveAutomatically { category: String, name: String, by_hand: u32, days: u16 },
    Unsubscribe { account: AccountId, email: String, name: Option<String>, unopened: u32 },
    ClearCodes { category: String, count: u32 },
    ArchiveInvites { count: u32 },
    TurnOnScreener,
}
```

- `days` and `noisy` come from the Phase 7 walk (cached); `personal` is mail
  that works like Priority or Important, `bulk` the rest.
- Recommendations, at most 4, each only when it applies:
  - `ArchiveOld`: a category working like Promotion, Newsletter or
    Notification with at least 20 Inbox threads older than 7 days and no
    archive setting;
  - `ArchiveAutomatically`: the person archived or trashed threads of one
    category by hand at least 4 times in 7 days (ops with origin Person,
    joined to the thread's clear category; if the ops table does not keep
    done ops that long, leave this one out and say so in the report);
  - `Unsubscribe`: a newsletter sender whose latest 6 are unopened and who
    offers a way out;
  - `ClearCodes`: Inbox threads in Sign-in codes older than a day;
  - `ArchiveInvites`: invites the tidy pass would archive but cannot (no
    `archive_answered`), or past invites still in the Inbox;
  - `TurnOnScreener`: the Screener is off.
- `dismiss_mail_recommendation { id }` (Write): stored for 30 days in a
  sealed singleton `mail_home` (step 6; read-change-write).
- Cost: everything but the walk is cheap; the walk is the cached one.

### 8.2 The view

`MailHome.svelte`, shown in the reading pane when nothing is open and
nothing is picked (today the list goes full width: keep the list at its
normal width and put the home in the pane instead). On the phone, a "Home"
button at the top of the mail list opens it as the detail screen.
- **Today**: four `StatTile`s -- Need your reply, Invites, In the Screener,
  Unread in the Inbox -- each opening its list.
- **Arrived, last 14 days**: one stacked column per day (personal, bulk),
  house style, labelled peak and last day; a sentence under it: "Most of it
  was bulk mail: 81% this week."
- **Noisy senders this week**: five rows: name, "42 this week · opened 3",
  and buttons Remove all…, Unsubscribe…, Screen out (each reusing Phase 2's
  ask, the unsubscribe flow, and `screen_sender` block).
- **Suggestions**: a card per recommendation with its own words and actions,
  mapped in the UI from `kind`:
  - ArchiveOld: "38 promotions older than a week" → [Archive them] [Do this
    automatically] (sets `archive_after_days: 7` on the category through
    the sorting store, after the same Trash-free preview);
  - ArchiveAutomatically: "You archived Promotions by hand 6 times this
    week" → [Archive them after 3 days];
  - Unsubscribe: "You haven't opened Morning Brew's last 6" → [Unsubscribe];
  - ClearCodes: "12 old sign-in codes" → [Move to Trash] [Automatically
    after a day] (asks, as any Trash setting does);
  - ArchiveInvites: → [Archive them];
  - TurnOnScreener: "Hold mail from new senders until you say yes" → [Turn
    on the Screener].
  Each card has a quiet "Dismiss".
- **Worth a look** (the owner asked about a "need to be aware" bucket; agreed
  as a card here rather than a list section, which would only grow): unread
  threads from the last 3 days in categories that work like Priority or
  Important, not already waiting on the person, at most 5, newest first;
  each row opens its thread, and a thread leaves the card once read. It
  comes from the same list queries (unread filter), so `MailHome` gains
  `worth_a_look: Vec<ThreadSummary { id, account, subject, from, date }>`;
  no model is asked. Hidden when empty.
- **Tidied**: "Tidied 214 today · Undo" when the tidy pass did something.
- Loading and error states; works at 390 px; keyboard reachable.

### Phase 8 checks

A service test of `mail_home` (counts, each recommendation appearing and
being dismissed); UI tests for the pure helpers (recommendation text, the
bulk sentence); UI checks as Phase 4; command checklist.

---

## Phase 9 -- The assistant manages categories and senders (Rust)

New core tools in `crates/jatayu-core/src/agent/tools/mail.rs`
(`Domain::Mail`, so they are in the Mail kit):

- `list_mail_categories` (Read): every category with its id, name,
  description, what it works like, its settings and its Inbox count.
- `save_mail_category` (Write): create (no `id`) or change one category:
  `name`, `description`, `works_like`, and any settings fields (only the
  ones given change). Then the service's post-save work (3.6) runs through
  a new `ToolContext` hook (wired in `agent/turn.rs` and `domains/meta.rs`,
  like `with_after_mail_write`; `None` in tests).
  - `keeps: Some(Keeps::Always)`: a category's description goes into the
    sorting model's prompt and its settings move mail, so the gate's
    keep-question applies when a stranger's words are in the turn, and it
    is refused over MCP.
  - `destructive_when`: the call sets or shortens `trash_after_days`, or
    sets `skip_inbox` -- with a `describe` naming the category and what it
    will do ("Move mail in Sign-in codes to Trash after 3 days").
  - Permission: the assistant needs `Permission::Remove` on every mail
    account to set `trash_after_days`, `Permission::Archive` for the archive
    settings and skip-inbox, `Permission::Edit` otherwise -- checked with
    `require_permission` for each account; refused naming the switch.
- `delete_mail_category` (Destructive, `describe`): refuses the last
  category of a kind.
- `preview_mail_category` (Read): what given settings would do now
  (`preview_category`).
- `screen_sender` (Write; Destructive when blocking): allow, allow the
  organisation, block or keep, as the command does; needs `Permission::Edit`
  (and `Remove` for block) on that account.
- `file_mail_from` (Write): send a sender's mail to a category from now on
  (`file_threads` scope sender, given an address and account).

The sign-in codes example must work end to end: "make sure sign-in codes are
auto-deleted in 3 days" → `list_mail_categories` finds Sign-in codes (or
the assistant creates it) → `save_mail_category { id: "codes",
trash_after_days: 3 }` → the confirmation card → saved, previewed in the
reply ("12 now, and new ones after 3 days").

Checklist for every new tool:
- `kits.rs`: add trigger words so these requests load the Mail kit:
  "category", "categories", "sign-in code(s)", "verification code(s)",
  "auto-delete", "auto-archive", "screener", "sender", "senders".
- `crates/jatayu-vault/tests/drafting.rs` `REFUSED_WHILE_DRAFTING` for each
  write (or give it a `build`).
- The name test `every_tool_that_deletes_says_so`: Destructive by effect
  only for `delete_*`; the others use `destructive_when`.
- No tool named `update_*` (or add it to `partial_patch.rs` COVERED with its
  test).
- `written()` in `crates/jatayu-service/src/agent/turn.rs`: the category
  tools → `Kind::Settings`; `screen_sender`/`file_mail_from` → `Kind::Thread`;
  and `mail_tool_change_kind` in `domains/meta.rs`.
- Every property has a description; `UPDATE_SURFACE=1` on the mcp snapshot.
- Tests in `crates/jatayu-vault/tests/mail_tools.rs` or
  `crates/jatayu-service/tests/mail_agent_tools.rs`: the sign-in codes
  example, a refusal without Remove permission, the destructive card for a
  Trash setting, delete refusing the last of a kind, and `screen_sender`.

### Phase 9 checks

`cargo.sh test -p jatayu-core --lib agent::tools`, `-p jatayu-vault --test
drafting --test mail_tools` (and the tools catalogue tests), `-p
jatayu-service --test mail_agent_tools --test mcp`; clippy; fmt.

## Delivered

Built Dec 18 2026 by opencode agents (DeepSeek V4.1 Flash): phases 1 to 3 one
after another, 4 to 9 in two parallel waves, each reviewed and corrected by
the supervisor, who did all the building and testing. Where the code departs
from the plan above:

- **Waiting on you.** One tinted section, as Phase 4 says. An invitation
  answered in a synced calendar is matched by its UID after every calendar
  sync (`domains/calendars.rs`, `sync_due`), within a window from 30 days
  before the invitations' own dates to a year after, since a moved event or
  a series is on file at another date than the mail says.
- **Tidy pass.** Still 500 threads per account per pass. The preview counts
  everything (up to 2,000 "did they write in it" checks per account) and
  says when a setting will take several passes (`PreviewCounts.spread`:
  "It moves a few hundred an hour, so this takes a while."). The "wrote
  in" check is made lazily, only for threads that would move. Invitations
  skip the "wrote in" and Sent guards, because answering one sends a
  message. "Keep the newest N" groups by the thread's first participant.
- **Screener.** Holds turn to passes once 1,000 senders are waiting, and the
  weekly look stops adding at that number. A reply in a thread the person
  wrote in passes, even from a faded sender. A held thread is released by
  any archive, Trash or move (`Vault::apply_thread_ops`), not only from the
  Screener. The built-in public domains come from the service
  (`publicDomains.builtIn`) rather than a copy in the UI; additions and
  removals are capped at 500 domains of 253 characters each. Deleting an
  account clears its holds and waiting senders.
- **Faded senders' card.** Keep, then a Block menu like a new sender's:
  Block; Block and move their mail to Trash (asks first, with the count);
  Block and unsubscribe.
- **Assistant.** `screen_sender` needs the Send permission to unsubscribe,
  and asks first when it unsubscribes or moves mail to Trash.
  `delete_mail_category` asks first. "Block" is not a Mail kit word, so
  "block out Friday" does not load the Mail tools.
- **Mail home.** Tiles: Waiting on you (replies and invitations), Follow up
  (nudges), In the Screener, Unread in the Inbox. The 14-day chart and the
  noisy senders share one read; noisy senders leave out Priority and
  Important mail and anybody the person writes to. The Unsubscribe
  suggestion uses the newest unsubscribe header kept on each sender's
  reading, with no extra walk. At most 200 dismissals are kept. It
  refreshes 1.5 s after mail changes, not on every selection.
- **Categories over the list.** The list bar's chips, as before, with a
  More chip for categories not shown as tabs (`ListBarView.menu`); a
  phone's title menu lists every category. `ListBar`'s `chipsOnPhone` is
  gone, having no users left.
- **Settings.** "Mail sorting" is under Accounts in the Apps group.
- **Limits.** `file_threads` moves at most 2,000 conversations per call.
  "Remove all from a sender" asks the index first, then makes one walk per
  account for the senders it could not answer.
- **From the code review.** A person's filing is stamped with the thread's
  newest message, so marking it read no longer drops it. Saving the list
  takes the label off threads in a deleted category (they are their kind's
  again, counted and listed alike), and the UI picks a kind's fallback as
  the service does. "Every kind needs a category" only refuses a save that
  removes the last of a kind, so a list saved before the rule still saves.
  Keep releases what the Screener held while the sender waited, and a
  thread that empties loses its hold. An answered invitation is archived
  once the answer has been sent, not when it is pressed, so an Undo send or
  a failed reply leaves it in the Inbox. Skip-Inbox archives only threads
  the Inbox holds, at most 500 a body pass. Undoing a Trash run archives
  again what was not in the Inbox (`TidyRun.outside_inbox`); threads of an
  undone run are left alone while the run is kept (14 days); and each run
  is logged as soon as its move lands.
- **Not checked by eye:** the phone layout, which depends on the phone app
  rather than the window's width. The desktop views were checked in a
  headless browser against the mock.
