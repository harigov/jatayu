# Working in this repository

**No debug builds unless asked.** Pass `--profile checked` to every
`cargo test`, `check`, `clippy`, `build` and `run` (or use `make` and
`scripts/test.sh`, which do it for you). `checked` is release's
optimisation with debug assertions on (see `Cargo.toml`), so the checks
behind `cfg(debug_assertions)` still run; it builds into `target/checked`.
`--release` is for building what ships (`make build`, the Docker image, the
phone apps). The debug profile, `target/debug`, only when somebody asks for
it -- `PROFILE=dev` for `make`, `JATAYU_PROFILE=dev` for the scripts -- because
its tree grew past 90 GB and filled the disk. Never free space with
`cargo clean --target`, which takes all of `target/` with it.

**Where to look.** Before changing a feature, read what is written about it.
Search for the part you need: `docs/design.md` alone is over 200 KB.

| For | Read |
|---|---|
| How a feature works and why | its section of `docs/design.md` (`grep -n '^## '`) |
| What was decided when it was built | `docs/plans/README.md`, the index of every design note by area |
| Adding a command, tool, worker, record, model provider, outside service, platform, card or app; where a file goes and what it is called | its section of `docs/plans/adding-things.md` |
| A prompt that learns from what the person does with its output | `docs/plans/learned-prompts.md`, then *A prompt that learns* in `docs/plans/adding-things.md` |
| Adding or moving a setting | `docs/plans/settings.md`: which page, which control, how long the words, how it saves |
| How anything looks: colour, type, surfaces, states, sizes, themes | `docs/plans/design-language.md` |
| What a thing is called, or any sentence on screen | `docs/plans/words.md`: the voice, and the one word for each thing |
| What the app says about itself (the **?**, and what the assistant answers from) | `ui/src/help/`: change a feature, change its page |
| A button, dialog, tooltip or keyboard shortcut | `docs/plans/consistency.md`: which shared part, what it says, what each key means |
| Anything drawn on a phone; Android and iOS builds | `docs/mobile.md` |
| The push relay | `docs/relay.md` |
| Code that differs by operating system | "Platforms: the convention" in `docs/plans/architecture-review.md`; `crates/jatayu-os/tests/platform_convention.rs` holds you to it |
| Which crate or folder holds what | "Project layout" in `README.md` |
| Commits, tests, generated files, seal labels, platform code | "Building" and "Contributing" in `README.md` |
| The extensions, the website, the launch film | the `README.md` in that folder |

Notes in `docs/plans/` are kept as written, so the code wins where they
disagree. Keep the docs true in the same change: `docs/design.md` when
behaviour changes, and a note in `docs/plans/`, with its line in the index,
for a new feature.

Shipping a change: `.agents/skills/ship/SKILL.md`.

## Patterns

What the whole application already does, drawn from every note above. Use
these; do not invent another. To change one, change it here, in the rulebook it
comes from and everywhere it is used, in the same commit.

**Where code goes**

- The lowest crate that can hold it. `jatayu-core`: records and rules, pure, no
  sockets, no tasks, today passed in. `jatayu-assistant`: its tools and prompts.
  `jatayu-service`: network, clock, models. `jatayu-app`: windows and this
  computer.
- What a client asks for is one `command!` in `crates/jatayu-service/src/domains`,
  never a Tauri command unless it is about this computer. Then the surface
  snapshot, `gen:api`, `ui/src/lib/types`, `ui/src/lib/api` and an answer in
  `ui/src/lib/mock`.
- In `ui/src`: `components/<app>/` draws, `lib/<app>/x.svelte.ts` is the store,
  `lib/<app>/x.ts` is the rules, tested in `ui/scripts`. `components/ui` and
  `lib/ui` know of no app.
- Stored bytes, seal labels and wire names never change. A new field is
  `#[serde(default)]` inside the sealed record. A new field, enum variant or
  editor node in anything sealed also raises `SCHEMA_VERSION`, once a release,
  with an empty step when no table changes, so that an older build refuses the
  vault instead of dropping what it does not know.
- An operating system's difference is one file per system behind one name,
  picked once.

**How a page is laid out**

- A page is a `column-page` with its content in a `page-column`, in the middle
  of a wide window, title and buttons on the same edges. `narrow` is for forms,
  settings and lists of names and values; writing is a `writing-column` in a
  `writing-page`. The tabs of one app share a width. No component sets a page width.
- An opened thing goes in the **right-hand column** beside its list
  (`DetailShell`), never a drawer or a dialog; on a phone it covers the list and
  has a way back. A `Sheet` is for a short question or for adding one thing.
- A page says its actions once: `inTopBar`, or a `ListBarSpec`, or `ActionPane`
  for an open thing. One filled button in a window, a few icons, the rest in the
  ⋯, and what deletes always there.
- Colours, sizes and spaces are tokens. Selection is neutral; red is late,
  failed or destructive; gold is Jatayu. Never a box inside a box.

**How it behaves**

- Ask for one thing, fill in the rest, and let the person correct it. A form of
  empty fields is the last resort, and "nothing found" always comes with the
  nearest guess or a way to put it in by hand.
- What people do daily is one press from Home and from its app's first page, and
  is in the command bar. An import is offered in setup, in its own app when that
  is empty, and in Settings.
- Save as they go. Act, then offer Undo; confirm only what cannot be undone.
- Beside the button, say what leaves the device or costs money.
- Every change is for a phone too: `phone.on` for layout, `app.can(…)` for what
  the host can do, never a width of your own. 44px to press, nothing on hover
  only, no keyboard raised before it is asked for, `--safe-*` at the edges.
- Sentence case and curly quotes. An error says what happened, then what to do.
- Anything that should get better from what the person does with it is a row in
  `LEARNABLES` (`crates/jatayu-core/src/learning`), never a learner of its own: the
  model decides what to learn, code keeps the evidence and what must always hold,
  nothing takes effect until the person has been told, and any of it can be undone.

**Before you write a … use …**

| Need | Use |
|---|---|
| Any control, dialog, list, empty or loading state | the table under "Where interface files go" in `docs/plans/adding-things.md`, then `ui/src/components/ui` |
| Reading again, a write in flight, saving as you type, the last answer only | `freshness.ts`, `writes.ts`, `autosave.ts`, `latest.ts` in `ui/src/lib/store`; `app.onLock` clears the store |
| A date or a time | `DateField`, `TimeField`, `DateTimeField` |
| A swipe, a pinch, a drag, a picture looked at full screen: anything a finger does | the table under "What a finger does" in `docs/mobile.md`; never a touch listener of your own |
| Anything in 3D | `ui/src/lib/ui/three-view.ts` to open, light and close it, or it keeps the graphics card's memory until the program ends |
| A key | a row in `ui/src/lib/shell/shortcuts.svelte.ts`, shown with `data-shortcut` |
| A toast, an Undo | `notify` in `ui/src/lib/ui/notify.svelte.ts` |
| A question to a model | `crates/jatayu-service-engines/src/quick.rs`, by tier, never by vendor; code does the counting and the dates |
| A question about a picture | `crates/jatayu-service/src/seeing.rs`, which falls back to another model and to prose |
| Words a stranger wrote, in a prompt | `prompt::fence` |
| An HTTP request | the clients in `crates/jatayu-service-base/src/http.rs`, and `read_capped` |
| Background work | a row in `SWEEPS`, or `worker::ensure`; never a bare `tokio::spawn` loop. Say what it does while locked |
| Telling the person something unasked | the router in `crates/jatayu-service/src/notices`, with an address that opens its subject |
| A delete | `keep_deleted` first, so it is in Recently deleted. Not Activity: cleared is cleared |
| A setting for one computer only | `machine_config`; anything that follows the person is in the vault |
| Something that should learn from what the person keeps, changes or dismisses | a row in `LEARNABLES`, `Vault::keep_case` for the evidence, `Vault::learned_section(..).render(..)` in the prompt; see *A prompt that learns* in `docs/plans/adding-things.md` |

**In the same change**: the help page, `ui/src/help/privacy.md` if something new
leaves the device, `docs/design.md`, the note in `docs/plans` and its line in
the index. Look at it at phone width, 900 px, 1440 px and 2560 px.
