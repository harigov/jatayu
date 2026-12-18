---
name: ship
description: Ship the current branch to main. Commit and push, review your own changes for regressions, quality, security and platform problems, run a code review, run the checks the change needs, then squash-merge to main with an empty description. Run it only when the user asks for it (/ship, $ship, "ship it").
disable-model-invocation: true
---

# Ship the current branch to main

This is the one copy of these instructions. Codex, opencode and Cursor load
this skill directly. Claude Code doesn't read `.agents/`, so
`.claude/commands/ship.md` only points here. Make every change in this file.

The user typed this command on purpose. Run every step without asking. Stop
and ask only in the cases listed under **When to stop**. Anything the user
typed after the command overrides the matching step, for example
"skip the review", "run everything" or "don't merge".

Work in the current checkout and on the branch that is checked out. Do not
create a new branch, and do not `git checkout main`. In a worktree, `main` is
usually checked out somewhere else.

## 0. Look first

- Run `git branch --show-current`. A worktree's folder name is often not its
  branch name.
- Run `git status` and `git diff --stat`. Make sure every change is meant to
  ship. Leave out stray files (exports, research notes, logs, screenshots) and
  name them in your report. Never commit secrets: `.env` files, tokens,
  credentials, or `.claude/settings.local.json`.
- Run `git fetch origin main`. Then
  `git log --oneline origin/main..HEAD` and `git diff --stat origin/main...HEAD`
  show you everything that will ship, not just the uncommitted part.
- Another agent may be working in this same checkout. Do not revert or
  reformat changes you did not make. Do not use bare `git stash`: the stash is
  shared across worktrees.

## 1. Commit and push

Commit the work on the current branch. Write a prose title that says what the
change does for the person using the app, in the style of `git log origin/main`.
Use no `feat:`-style prefixes. In the body, say why. If your harness asks for
an attribution trailer (for example `Co-Authored-By:`), end the message with
it.

Push the branch with `git push origin HEAD`. If the remote refuses it because
of permissions, see **Pushing** below.

## 2. Review your own change

Read the full diff against main (`git diff origin/main...HEAD`), not just the
last commit. Read the code around each hunk too: callers, tests, and the
other side of any contract it touches (Rust ↔ `ui/src/lib/types.ts`, command ↔
generated client, record ↔ storage). Look for problems in four areas.

**Functional regressions.** Behaviour that used to work and now doesn't. Edge
cases: empty, missing, very large, duplicated, concurrent, offline, partial
failure, cancellation. Time zones and day boundaries. Migrations and data
already on disk: a new schema step, a changed serde field, or a renamed
setting has to read vaults written by the previous release. Error paths that
now swallow, panic or hang. The UI states for loading, empty and error.

**Quality and maintainability.** Duplication of something the codebase
already has. Dead code, leftover debug output, TODOs. Names and comments that
no longer match the code. Functions doing two jobs. Tests that assert nothing
useful, or that depend on the clock or on test order.

**Security.** Untrusted input reaching HTML, SQL, shell, file paths or URLs.
Untrusted input means mail, web pages, feeds, files, model output and
anything from the network. Check for injection, path traversal and SSRF.
Secrets or personal data in logs, errors, notifications or analytics. Missing
auth or ownership checks on server and web routes, and on MCP and phone
endpoints. Weakened CSP, sandbox or capability files. New dependencies: are
they needed, maintained, and pinned? Data written outside the sealed vault.

**Platforms.** The app ships for, and must keep working on:
- Linux x86_64 (WebKitGTK, X11 and Wayland, GNOME and others)
- macOS 11+ on Apple silicon (WKWebView)
- Windows x64 (WebView2, static CRT, `\` paths, CRLF, case-insensitive files)
- the iOS and Android phone apps (Tauri mobile, `jatayu-phone` Swift and Kotlin)
- the web app over Tailscale, including Safari on a phone
- the self-hosted Docker server (linux/amd64, Postgres) and local SQLite vaults
- the browser extension (Chrome, Firefox, Safari)
- the CLI and the Matrix chat bot

For each hunk, ask which of these run it. Things to check:
- `cfg(target_os)` branches: does every branch still compile and agree with
  the others?
- Paths, line endings, file locking, permissions, keychains, notifications,
  tray and window behaviour.
- Audio devices, webview CSS and JS differences (WebKitGTK and Safari lag
  Chromium).
- Touch and small screens.
- Anything the phone or web client cannot reach.
- Both SQL dialects.

Fix what you find, then commit and push again.

## 3. Code review

Get a review from outside your own reasoning, then fix every finding. Use the
first of these your harness offers:

1. **Its own review command.** In Claude Code, run the `code-review` skill
   (`/code-review`) on this branch. In Codex, run
   `codex review --base origin/main`.
2. **Another agent's reviewer installed on this machine**, run
   non-interactively. For example, from an agent that is not Codex:
   `codex review --base origin/main`.
3. **A fresh subagent** with no context from this session. Give it the diff
   (`git diff origin/main...HEAD`) and ask it to find correctness bugs, with a
   concrete failure scenario for each.
4. **None of those:** do a second pass yourself, aimed only at correctness.
   Go hunk by hunk and ask "what input makes this wrong?"

Address every finding. Fix it, or, if it is wrong, say why in your report. Do
not drop findings silently. Commit and push the fixes.

## 4. Sanity checks: run what the change needs

Every cargo command here takes `--profile checked`: release's optimisation
with debug assertions on, so `cfg(debug_assertions)` code and the checks
behind it run as they do in CI's debug build, in `target/checked`. The debug
profile only when the person asks for one: its tree ran past 90 GB.

Size the checks to the change. Full suites cost a lot of time and money, and
CI runs everything again on `main` after the merge. Pick from the table below
by what the diff touches. Filter tests to the modules you changed
(`cargo test --profile checked -p <crate> <module>::`), and add the integration tests in
`crates/<crate>/tests/` that exercise them.

**Go comprehensive only for changes to core platform code.** That means:
`jatayu-core` record types, `jatayu-vault`, the `jatayu-store-*` crates, the
schema or migrations, the wire protocol or command surface, auth, sync
engines, `Cargo.lock` or toolchain bumps, and changes across many crates.
Then run what CI runs:
- `cargo fmt --all -- --check`
- `cargo clippy --profile checked --locked --all-targets -- -D warnings`
- `cargo clippy --profile checked --locked -p jatayu-app --all-targets -- -D warnings`
- `cargo test --profile checked --locked --no-fail-fast` (`scripts/test.sh` caps memory)
- `cargo test --profile checked --locked -p jatayu-app`
- the speech line if you touched it
- `npm --prefix ui run check`

Always, for any Rust change:
- `cargo fmt --all -- --check`.
- Clippy with `-D warnings` on the touched crates.
- If a struct, enum or function signature changed in a crate others depend
  on, run `cargo check --profile checked --workspace --all-targets` first. Other
  crates' tests build those types too.

Choose the rest by what the diff touches:

| The diff touches | Also run |
|---|---|
| Only one crate's internals | That crate's tests, filtered to the changed modules |
| `jatayu-app` (desktop/phone shell) | `cargo clippy --profile checked --locked -p jatayu-app --all-targets -- -D warnings`, `cargo test --profile checked --locked -p jatayu-app` filtered |
| Speech, voice, local models (`--features speech,decisions`) | `cargo clippy --profile checked --locked -p jatayu-service --all-targets --features speech,decisions -- -D warnings`, filtered tests with the same features; `cargo clippy --profile checked -p jatayu-chat --features speech` if chat calls into it |
| A command, its params or result, a change kind | `cargo test --profile checked -p jatayu-service --test surface --test mcp --test change_events`; `npm --prefix ui run gen:api` and commit the regenerated client; add a new change kind to `KINDS` in `ui/scripts/live.test.mjs`; list a new `effect: Write` command with no `change:` in `INVISIBLE` in `jatayu-service/src/command.rs` |
| A record type in `jatayu-core` (fields, serde, doc comments) | `cargo test --profile checked -p jatayu-core --features schema --test schema`, `cargo test --profile checked -p jatayu-vault --test frozen_vault`, `npm --prefix ui run check:types-drift`, plus the mirror in `ui/src/lib/types.ts` |
| SQL, storage, schema version | `cargo test --profile checked -p jatayu-store-sqlite` and `-p jatayu-store-postgres` (`make test-postgres` gives a throwaway Postgres), the schema goldens; if `main` took the same schema number meanwhile, renumber yours |
| Mail, calendar, chat sync | That crate's tests; `make test-mail` / `test-imap` / `test-caldav` / `test-matrix` only when the protocol code itself changed |
| `ui/` | `npm --prefix ui run check` on Node 24 (`ui/.nvmrc`); for visible changes, load the page in a headless browser and look |
| `extensions/browser/` | `node --test extensions/browser/test/*.test.mjs` and `node scripts/package-extension.mjs --check` |
| `cfg(target_os = …)`, `jatayu-os`, `jatayu-phone`, `jatayu-apple-speech`, Swift or Kotlin | Android: `. scripts/android-env.sh`, then `cargo check --profile checked -p jatayu-app --target aarch64-linux-android --lib`, if the SDK is installed. macOS, iOS and Windows cannot be built from Linux: reason through the code, and say in your report that the Platforms workflow on `main` is the compile check |
| `Dockerfile`, `docker/`, `compose.yaml` | `docker build` only if the change affects the image's contents |
| Docs, comments, markdown only | Nothing to run |

Snapshot tests accept intended changes with `UPDATE_SURFACE=1` (surface, mcp,
change_events, frozen_vault) or `UPDATE_SCHEMA=1` (record schema). Read the
snapshot diff before you commit it.

Fix every failure that your change causes. A failure in code you didn't touch
might be a flake. Re-run it once, and check whether it fails on `main` too,
before you treat it as yours. Known flakes:
- Clock-dependent UI tests: run `npm --prefix ui run check` with `TZ=UTC`.
- Tests that cross midnight or a month boundary, either local time or UTC.

Report any flake you saw. Don't hide it.

Build hygiene:
- A build can rewrite `Cargo.lock` with changes you didn't intend. Check
  `git diff Cargo.lock` before you commit. CI builds with `--locked`.
- Kill only processes you started, and kill them by PID.
- Don't share another session's `CARGO_TARGET_DIR`.

Commit and push the fixes.

## 5. Squash-merge to main, empty description

"Empty description" means the commit on `main` has only a title, plus the
attribution trailer if your harness wants one. The longer "why" body stays on
the branch commits.

1. Commit anything left and push the branch.
2. Get the current main from the remote you push to:
   `main=$(git ls-remote <push-url> refs/heads/main | cut -f1)`.
   Don't use `FETCH_HEAD`: another session can overwrite it.
3. Make sure `main` is in the branch: `git merge-base --is-ancestor $main HEAD`.
   If it isn't, `git merge origin/main` into the branch. A merge doesn't need
   a force push; a rebase would. Resolve conflicts, regenerate any snapshots
   both sides touched, re-run the checks from step 4 that the merge affects,
   then commit and push.
4. Build the squash from the branch's tree without rewriting the branch:
   `sq=$(git commit-tree "HEAD^{tree}" -p "$main" -m "<title>" [-m "<trailer>"])`.
5. Verify it before you push:
   - `git diff --quiet HEAD "$sq"` (same tree)
   - `git rev-list --count "$main..$sq"` is `1`
   - `git diff --stat "$main" "$sq"` shows only this branch's changes
6. `git push <push-url> "$sq:refs/heads/main"`. This is a fast-forward. If git
   refuses it, `main` moved: go back to 2.

Leave the local branch as it is afterwards. Then report the new `main` SHA.
CI (`Check` and `Platforms`) runs on `main` after the push. Report the run
(`gh run list --branch main --limit 3`), but don't wait for it unless the
user asks.

## Pushing

Push to the repository `origin` points at. If GitHub refuses with "permission
denied to <account>", the default SSH key belongs to an account without write
access. Look in `~/.ssh/config` for a `Host github.com-*` alias that maps to
the owner's key. Push by URL through it, for example
`git push git@github.com-<alias>:harigov/jatayu.git <ref>`, and leave the
configured remote alone. `gh` may be logged in as a read-only account. Pushing
directly doesn't need `gh`.

Don't force-push unless the user asks. If you rebased a branch that was
already pushed, use `--force-with-lease=refs/heads/<branch>:<old sha>`, never a
bare `--force`.

## When to stop

Stop and ask the user, saying exactly what would be pushed where, if:
- your harness's permission system refuses a push to `main`. Do not retry it
  in a different form.
- merging `main` gives conflicts in code you don't understand, or in another
  agent's uncommitted work.
- a check keeps failing and the fix would go beyond this change.
- a review finding asks for a design change the user should decide.

## Report

Keep the report short:
- the branch, and the SHA now on `main`
- what the self-review and the code review found, and what you did about each
- which checks you ran, which you left to CI, and why
- any flakes, skipped files, or open questions
