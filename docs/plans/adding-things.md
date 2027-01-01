# Adding things: where each kind goes, and what tells you it is not finished

Status: kept true, not a record of one day. Change it in the same change that
moves what it describes. `ui/scripts/docs-paths.test.mjs` fails when a file
named here is gone.

Each recipe lists the edits in order. Where the compiler or a test asks for a
step, the recipe says so, and you can follow the errors. **By hand** marks a
step that nothing asks for.

A path that starts with a crate leaves out `crates/`.

## Before you start

- **Look for the part that already does it.** Every section below names the one
  place its kind of thing is done. A second HTTP client, a second popover or a
  second timer loop is what this page exists to prevent.
- **Put a thing in the lowest crate that can hold it.** What a record is and
  what may be done with it: `jatayu-core`, which opens no socket and starts no
  task. What the assistant does with records and is told: `jatayu-assistant`,
  on top of the core. What needs the network, a clock or a model: the service.
  What needs a window, a microphone or a tray: `jatayu-app`. Three tests hold the
  layers:
  `jatayu-core/tests/layering.rs`, `jatayu-service/tests/boundaries.rs` and
  `jatayu-os/tests/platform_convention.rs`. Their lists of exceptions only
  get shorter.
- **Lock, scope and change are part of the thing.** Anything that holds what the
  vault holds is cleared when it locks. Every command says who may call it and
  what it changes.

## Names

| Thing | Named | Example |
|---|---|---|
| A command | what it does, `verb_noun`, in the person's words | `save_task`, `list_trashed` |
| An assistant tool | the same shape, and the same verb for the same act | `create_task`, `update_task` |
| A check that saves nothing | `check_…` | `check_web_search` |
| A trait | what it does for its caller, not `…Trait` or `I…` | `CalendarWriter`, `Fetcher` |
| An implementation | who it is for | `google.rs`, `caldav.rs`, `linux.rs` |
| A module of one system | `linux`, `macos`, `windows`, `unix`, `android`, `ios`; `none` where there is nothing to do, `other` for the rest | |
| A Rust module | the subject, one word, no `utils` or `helpers` for a whole area | `retry`, `freshness` |
| A component | what it is, then its kind: `…Card`, `…View`, `…Sheet`, `…Row`, `…Panel`, `…Tab` | `BriefCard`, `MailView` |
| A store | the app, `x.svelte.ts`; its rules, with no state, `x.ts` beside it | `mail.svelte.ts`, `mail.ts` |

A name that is stored, sent or sealed never changes, however wrong it has
become. `role` is an area for ever. See the rule in
[architecture-refactor.md](architecture-refactor.md).

## A command

One thing a client can ask for. The table in `jatayu-service/src/domains/` is the wire.

1. In the file of its domain in `jatayu-service/src/domains/`: the arguments, the
   function, and its `command!` entry with scope, effect, change and signature.
   A command that takes a password or a recovery code also declares `secret:`,
   which puts it behind the server's lockout.
2. `UPDATE_SURFACE=1 cargo test --profile checked -p jatayu-service --test surface`, then
   `npm --prefix ui run gen:api`. A call that only names its arguments is
   written for you, in `ui/src/lib/generated/api.ts`. Add its name and the
   order of its arguments to `ui/src/lib/generated/positional.json`. One that
   does more goes in its domain's file in `ui/src/lib/api/`.
3. A type of its own: in its domain's file in `ui/src/lib/types/`.
   `npm --prefix ui run check:types-drift` compares it with the Rust.
4. A mock answer, in its domain's `ui/src/lib/mock/mock-….ts`, with its name in
   that file's `*_COMMANDS`. `mock-coverage.test.mjs` asks for it.
5. If it writes: say what changed with `change:`, and give it a row in
   `jatayu-service/tests/change_events.rs`. If nothing anybody draws changes, say
   `unannounced: true` and why. A test asks for one or the other.
6. If a client sends it on a timer, `idle: true`. Every other command counts as
   somebody at the keyboard, and keeps the vault open.

A new **domain** also needs its module and its `COMMANDS` in
`jatayu-service/src/domains/mod.rs` (a test finds a table that is not in
`catalog()`), a `Scope`, and a change `Kind`.

A page that offers a command only some can use asks first. `app.can(…)` is what
the device holding the vault can do; `app.mayChangeDestinations` and
`app.mayAddPrograms` are what this caller may change (the command `caller_may`,
which asks the functions that enforce it, so a new rule goes there); and
`app.vaultHere`, `app.vaultPlace` and `app.elsewhere` say where the vault is.

A command of **this computer**, not of the vault, is a Tauri command in
`jatayu-app/src/commands/`, listed in the `generate_handler!` of `desktop.rs`,
`mobile.rs` or both. The build script reads those lists.

## A tool for the assistant

- **It reads or changes records.** One `tool!` entry in the file of its domain
  in `jatayu-assistant/src/tools/`, added to that file's list. The catalogue's tests
  ask what it keeps, what it hears, and whether what it deletes can be named.
  Then regenerate `jatayu-service/mcp.json`. A tool that must not be offered to
  other programs goes in `NOT_OVER_MCP` in the same `mod.rs`.
- **It needs the network, a model or this computer.** It belongs to the service:
  a spec and a builder side by side in its family's file, in
  `jatayu-service/src/agent/`. The spec says its effect, whether it asks first,
  and its line on the card. A tool with no spec fails a test.
- **What follows a write**, for either, is said in
  `jatayu-service/src/agent/aftermath.rs`, for each door it can come through: a
  turn, and a direct call from another program. The kind of record that changed is
  `written` for a turn and `change_of_direct_call` for a direct call. What to
  wake or fetch is a row of `follow_ups`, for both. **By hand**: decide both
  doors. A test fails for a row that no turn carries out.

`jatayu-service/tests/offered_tools.txt` is every tool each kind of turn is
offered, in order. Read its diff: a tool in the wrong kind of turn is a
security question, not a detail.

## A prompt that learns

A prompt that should get better from what the person does with its output
does not learn on its own. It is a row in `LEARNABLES`, and the model writes a
short learned section that goes into the prompt. The design is in
[learned-prompts.md](learned-prompts.md). Its steps, in order:

1. **A variant of `Learnable`** in `jatayu-core/src/learning/mod.rs`, and its
   row in `LEARNABLES`: `name`, `about` (said to the person), `purpose`,
   `never`, `evidence`, `length` and `needs` (`Needs::Assistant`, or
   `Needs::MailWriting` for a mail account). The words are read by the model,
   so they are written as carefully as a prompt, and may be tuned later. **The
   spelling never changes after it ships**: the variant's `as_str()` name is
   stored with its cases and sections, so renaming it orphans them.
2. **Its evidence is kept once, in the vault call that does the thing**, not
   in a sweep afterwards. Build a `LearningCase::new(prompt, act, at)` with
   `.made(..)`, `.became(..)`, `.why(..)`, `.from(CaseSource::..)` and
   `.facts(CaseFacts { .. })`, and pass it to `Vault::keep_case`. Set
   `case.version` to `learned(prompt)?.version_at(when_it_was_made)`: the version
   the section had when Jatayu made the thing, so that the counts say how that
   version did. `keep_case` does nothing when learning is off for the prompt.
3. **The section goes in the prompt after its fixed rules and outside the
   fence**: `Vault::learned_section(prompt).render(labels)`. Lines Jatayu wrote
   are its own words, not other people's, so they are not fenced. An empty
   section renders `None`, and the prompt is then byte for byte what it was.
4. **Code holds what no model can promise**, and already does it for every
   prompt: each new or changed line names real cases of this prompt, and only
   the person's own doing (`checks.rs`); no link, address, long number or
   quoted paragraph is kept (`carries_content`); the line length is capped and
   the spec's `length` caps the section; `needs` is checked when a case is
   kept and again when it is read; other people's words are fenced and never
   evidence, and a second model that has not seen the first one's reasons
   judges every difference (`second.rs`, without the mail or the transcript);
   a waiting version is told (`Learned::tell`) before it counts, and any of it
   can be undone (`Learned::undo`). A gate for sending, deleting, sharing or
   spending is code, and no line reaches it.
5. **Counts are told as numbers from code**, never counted by a model. Use
   `learning::counts`, or `learning::numbers` for a plan, and put the figures
   beside the section.
6. **Its passes** run in `jatayu-service/src/learning/`, started by one row in
   `SWEEPS`. Say there what it does while the vault is locked: nothing, and it
   catches up on unlock.
7. **Tests**, in `jatayu-core/src/learning/tests.rs` and beside the prompt:
   `every_prompt_declares_itself` (each variant has its row, and the name
   round-trips); a case kept, with the version it was made under; an empty
   section changes nothing, as `a_prompt_with_nothing_learned_carries_nothing`
   holds; a learned line is followed, so that the request the prompt makes
   carries it. A line that cites another prompt's case, or a source no longer
   allowed, is refused.
8. **Help and privacy**: the page for the feature says that it learns and how
   to undo it (`ui/src/help/`, by the rule in *A page of help*). If its cases
   leave the device, on a night or otherwise, its row goes in the table in
   `ui/src/help/privacy.md`.

**Not for this.** What can be counted is counted, and told as numbers: it is
not learned. A fact about the person is a memory, in `Memory`, with its own
rules. A setting they already have is a setting. And anything with no sign of
what the person thought of it, such as a page they only looked at, has no
evidence to learn from.

## Work in the background

Nothing in the service starts a bare `tokio::spawn` loop.

| What | Where |
|---|---|
| Something to look at every minute or so | a row in the scheduler's `SWEEPS`, in the order the comments there give |
| A loop with a clock or a wake-up of its own | `ensure` and the waits in `jatayu-service/src/worker.rs`: started once, restarted if it fails, stopped by the lock |
| A queue of jobs with a file or a download each | the `Worker` trait in `jatayu-service/src/news/work.rs` |
| Something the assistant does over minutes or days | a job kind, `jatayu-service/src/jobs/` |

Decide what it does while the vault is locked, and say so where it starts.

## A kind of record

1. The type, in `jatayu-core`, and its id in `id.rs`.
2. A row in `record_kinds!` in `jatayu-core/src/record.rs`. Every column is a
   question: the word it is sealed under, what to call one that is missing,
   whether it can serve a goal, whether it has secrets, and which part of an
   export carries it. **The sealing word is for ever.** Pin it in
   `jatayu-core/tests/pinned_strings.rs`.
3. If it can be deleted by mistake, a row in `trash_kinds!` in
   `jatayu-core/src/trash/mod.rs`, and its pictures in `blob_refs` there, or
   they are lost while it waits in Recently deleted.
4. Its store trait and the shared tests every backend runs
   (`jatayu-core/src/store/conformance/`).
5. Its table, as a new step in `jatayu-store-sql/src/schema.rs`. A new vault is
   built from the same steps, so there is one place to write it. A line for it
   in `jatayu-store-sql/src/check.rs`, so `jatayu check` opens its rows.
6. A frozen vault that has one. Each generation under
   `jatayu-vault/tests/fixtures/` is written once, so a new kind goes into what
   the next one is built from (`tests/support/since.rs` is what `frozen-1.0`
   adds): see `tests/fixture_writer.rs`.

## A field, a variant or an editor node

Anything new inside something sealed -- a field of a record, a variant of an
enum, a node or mark of the editor -- raises `SCHEMA_VERSION` in
`jatayu-store-sql/src/schema.rs`, with an empty step when no table changes. An
older build saves a record without what it does not know, so it has to refuse
the vault instead. Once a release is enough.

1. The field, `#[serde(default)]`, so what is already stored reads as before.
2. `SCHEMA_VERSION`, if this release has not raised it yet.
3. A node or mark: its name in `jatayu-core/src/editor_names.rs`.
4. `UPDATE_SCHEMA=1 cargo test -p jatayu-core --features schema --test schema`,
   then `UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes`.

## A provider of a model

Three questions come up for each kind: where does it send, does it need a key,
and what is it called. They are answered once, on the type in core.

| Kind | Core | Service | Interface |
|---|---|---|---|
| Chat, speaking the OpenAI way | nothing | nothing | a preset in `ui/src/lib/models/vendors.ts` if people should be offered it by name |
| Chat, with a difference | its host, in `jatayu-core/src/llm/vendor.rs` | what it wants written differently, in `jatayu-service-engines/src/llm/dialect.rs` | the preset |
| Listening | a `TranscriberConfig` | a `Transcriber` in `jatayu-service-engines/src/speech/transcribe/` | the preset |
| Speaking | a `SynthesiserConfig` | a `Synthesiser` in `jatayu-service-engines/src/speech/synth/` | the preset |
| Pictures | an image engine | a painter in `jatayu-service-engines/src/images/` | the preset |

A **model that runs here** is in `jatayu-models`, and has nothing to do with the
table above. Its name goes in core (`LocalModel`, `LocalVoice`, `LocalDecisionModel`
or `LocalImageModel`), and its download is an entry in the file of its kind in
`jatayu-models/src/local/files/` (`speech.rs`, `filters.rs`, `decision.rs`, `voice.rs`,
`image.rs`): its files, their sizes and their checksums. A line in `CATALOGUE`, in
`mod.rs` there, lists it. The download, the progress and the check are shared, in
`download.rs`. Its name and voices, for the
picker, are in `ui/src/lib/models/local-voices.ts` or beside it, and a test
compares them with the Rust.

A family we already run needs nothing more. A new one (its own prompt, languages or
runtime) is one adapter in `jatayu-models/src/speech/`, `jatayu-models/src/local/` or
`jatayu-models/src/images/`, for when it runs in this process. Do not ask there, or in a
feature, where it runs: `jatayu-models/src/place.rs` has decided before the adapter is
reached, and the worker, the client of a model server and the server's API carry any
model by its id. A test in `jatayu-model-server/src/pick.rs` goes over the catalogue
and fails for one the API cannot name.

Callers ask for "the speech model" or "the small model". None names a vendor.

## A service on the internet

1. **Core builds the request and reads the answer; the service only sends it.**
   `jatayu-core/src/weather.rs`, `jatayu-core/src/maps.rs` and `jatayu-core/src/websearch/` are the pattern. Then the
   reading has tests that need no network.
2. **Send through `jatayu-service-base/src/http.rs`.** Which client is a security
   decision: `client` for an address the person gave, `public_client` for one a
   stranger wrote (mail, a feed, a page), `keyed_client` for one fixed host that
   gets a key. `read_capped` for the body. Errors go through `strip_url`, or a
   key in an address ends up in a log. Never fall back to a plain client when
   one cannot be built.
3. **Say what went wrong in the same words.** 401 is `FORBIDDEN` and sends an
   account to be signed in again; 429 is `RATE_LIMITED`, and
   `jatayu-service-base/src/retry.rs` has the waits; no answer is
   `UNREACHABLE`; an answer that makes no sense is `UNREADABLE`.
4. **A key is a secret of the vault**: an owner kind in core, pinned, stored with
   `with_secrets`, a `Debug` that hides it. The interface learns that it is set
   and its last four characters. Draw it with `SecretRow`, and give it a
   `check_…` command that saves nothing.
5. **Test against a fake server**, over the client's test origin, including a 401,
   a 429 and a cut-off body.
6. Name it in `docs/design.md` where it says what leaves the computer.

| To add | Edit |
|---|---|
| A search engine | a variant of `Engine` in `jatayu-core/src/websearch/engine.rs` and its file beside it; its row in `ui/src/components/settings/parts/SearchEngineSettings.svelte` |
| A source of health data | a crate like `jatayu-source-libre`, against the contract in `jatayu-sources`; a feature and a line in `sources()` in `jatayu-service/src/health/connectors/mod.rs`. No command and no interface: it draws itself from what it declares |
| A calendar with an API of its own | a provider in `jatayu-core/src/account.rs`; a source and a writer in `jatayu-service/src/accountcal/`, over the shared REST helper there |
| A place to keep backups | a variant in `jatayu-core/src/backup.rs`; a file in `jatayu-service/src/backup/` opened by `target.rs`; its form in `ui/src/lib/settings/backup.ts` |
| A document format | a file in `jatayu-service-docs/src/formats/`, and its row in `mod.rs` |
| A service to connect to | a row in `crates/jatayu-core/src/connection/presets/`; see *Adding a service* in `connections.md` |

## Something one system does differently

Feature code asks no question about which system it is on. Write a file for each
system with the same names and signatures, and pick one where the feature is
declared. The rule, with an example, is "Platforms: the convention" in
[architecture-review.md](architecture-review.md), and a test holds you to it.

- A question every crate asks goes in `jatayu-os`.
- What the assistant can do on this computer goes in `jatayu-app/src/desk/`.
- What a phone does goes behind `jatayu-phone`, in Kotlin and in Swift.
- Whether a host can do something at all is `jatayu_service::host::capabilities`, not
  a `cfg`.
- A page asks `app.can(…)` about the host and `app.vaultHere` about where the
  vault is. What this device can do is separate (`meetings.canRecord`), and its
  own words are `handheld()` in `ui/src/lib/platform.ts`.
  `platform-questions.test.mjs` fails a new component that reads `mobileShell`,
  `isWeb` or `inShell` itself.
- A file that leaves the app goes through `jatayu-app/src/handoff.rs` and
  `ui/src/lib/files/handoff.ts`, never a save dialog or a download of its own.

Linux checks do not compile the others. Android: `. scripts/android-env.sh`
and clippy for `aarch64-linux-android`. macOS, Windows and iOS: run the
**Platforms** workflow on your branch before you merge.

## A window over other apps, or a card in the corner panel

- **A window**: a `Popup` in `jatayu-app/src/overlay.rs`, in `POPUPS`, with the
  few service commands its page may call. What it may ask of the shell is its
  own file in `jatayu-app/capabilities/`.
- **A card** in the panel: a variant of `Owner` in `jatayu-app/src/panel/`. It
  does not compile until it says, in `owners.rs`, what a press means and what a
  lock takes down. Hold its cards in `Cards` (`held.rs`), which will not show one
  after a lock.
- **The microphone or the speakers**: claim them from the `Floor` in
  `jatayu-app/src/audio/floor.rs`, which knows who gives way to whom.

## Where interface files go

`ui/src/components` and `ui/src/lib` have the same folders, one for each app or
subject. A component goes with the app that draws it, its rules and its store in
the folder of the same name under `lib`. Parts any screen could use go in
`ui/src/components/ui`, with what they compute in `ui/src/lib/ui`. A shared part
knows about no app: pass it what it needs.
`structure.test.mjs` holds this.

**Look in `ui/src/components/ui` before you write markup.** What is there, by the
question it answers:

| Need | Part |
|---|---|
| One of a few, side by side | `Segmented` (a setting: `ChoiceRow`) |
| Something open beside a list | `DetailShell`, `PaneHeader`, `ActionPane` |
| A row in a sidebar, a group, a name being typed | `SideRow`, `SideHead`, `SideName` |
| Picking many rows of a sidebar to act on | `SidePick`, `SidePickRow` |
| Something that opens over the page from a button | `Popover`; to pick from a list with a filter, `SearchList` |
| A question that stops everything | `ConfirmDialog`, `ChoiceDialog`, `Sheet` |
| A list with nothing in it, or still loading | `EmptyState`, `Loading` |
| A long list | `VirtualList` |
| A figure, a bar, a chart | `StatTile`, `Figure`, `Meter`, `ShareBar`, `ColumnChart`, `charts/` |

What each says and which keys it takes: [consistency.md](consistency.md). How it
folds on a phone: [../mobile.md](../mobile.md).

## A setting

[settings.md](settings.md) has the order, the page it goes on, the row that
draws it and the words.

## A card

1. An entry in `WIDGETS` in `ui/src/lib/boards/dashboard.ts`: its name, its app,
   its sizes, and what it needs read.
2. Its component. A card of the Overview store: in `ui/src/components/cards/`
   and in `OVERVIEW_CARDS` in `registry.ts`, which does not compile without it. A
   card an app reads for itself: a branch of that app's panel.
3. `npm --prefix ui run gen:cards`, which tells the assistant there is one.

## An app

`ui/src/lib/apps.ts` is the table. Adding to `APP_ORDER` leaves the rest as
compile errors: its entry in `APPS`, its place in the bar, its colour, and
whether its reloads wait while it is off screen (`BY_APP` in
`ui/src/lib/live.svelte.ts`). **By hand**: its row in `OFFERED` in
`ui/src/lib/onboarding/first-run.ts`, its page of help (below), and its line in
`README.md`.

Its store keeps to what the others do:

- `Freshness` (`ui/src/lib/store/freshness.ts`) decides whether to read again.
- `Writes` (`ui/src/lib/store/writes.ts`) keeps a write in view until it lands, so
  that closing the window waits for it.
- `app.onLock` clears it. A store with something to clear and no `onLock` fails
  a test.
- `cardRead` (`ui/src/lib/store/card-read.svelte.ts`) is the read behind a card.

Its window and its own icon on a computer ([separate-apps.md](separate-apps.md)),
all **by hand**:

- Its row in `APPS` in `crates/jatayu-app/src/windows.rs`, without which it has
  no window.
- Its glyph and colour in `scripts/app-icons.mjs`, then `make app-icons`, which
  draws `crates/jatayu-app/icons/apps/<section>.svg` and `.ico`. Both are checked
  in. Look at all of them side by side at 32 pixels.
- Its row in `ABOUT` in `crates/jatayu-app/src/appicons.rs`, and its picture in
  `appicons/linux.rs` and `appicons/windows.rs`. A test there fails for an app
  other than Home and the Assistant that lacks either.
- Its name in both installers' cleanup, `crates/jatayu-app/windows/app-icons.wxs`
  and `installer-hooks.nsh`. A test in `appicons.rs` fails for one left out.
- What a link from another app's window can open in it: `OPEN` in
  `ui/src/lib/shell/open-record.ts`.

## A page of help

`ui/src/help/<id>.md`, with its head: `title`, `about`, `group`, the `app` or
`settings` it is for, `order`, `related`, and the `words` people type for it that
the page does not say. Then its name in `FILES` in
`jatayu-assistant/src/tools/help.rs`, which is how the assistant reads it. Every app
and every page of Settings needs one, and `ui/scripts/help.test.mjs` says which is
missing. If the feature sends something somewhere new, add its row to the table in
`privacy.md`: that is the one list, and it says it is complete.

## What to run

| You changed | Run |
|---|---|
| Rust | `make lint`, and the tests of that crate |
| A command, a tool, a change kind | `cargo test --profile checked -p jatayu-service --test surface --test mcp --test change_events` |
| The interface | `npm --prefix ui run check` |
| How something looks | `node scripts/phone/check.mjs` from `ui/`, before and after, and `ui/scripts/phone/compare.py` on the two |
| Anything behind a `cfg` | the Platforms workflow |

A snapshot that changed is a question about your change. Read its diff before
you accept it.
