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
