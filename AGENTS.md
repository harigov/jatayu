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

Shipping a change: `.agents/skills/ship/SKILL.md`.
