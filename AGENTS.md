# Working in this repository

**Build release only.** Pass `--release` to every `cargo build`, `test`,
`check`, `clippy` and `run` (or use `make` and `scripts/test.sh`, which do it
for you). Everything then goes into `target/release`. A debug tree,
`target/debug`, is built only when somebody asks for one -- `PROFILE=dev` for
`make`, `JATAYU_PROFILE=dev` for the scripts, or plain `cargo` without
`--release` -- because it grew past 90 GB and filled the disk. Never free space
with `cargo clean --target`, which takes all of `target/` with it.

Shipping a change: `.agents/skills/ship/SKILL.md`.
