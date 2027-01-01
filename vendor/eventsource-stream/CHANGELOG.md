# Changelog

## 0.2.3, patched for Jatayu

Vendored from crates.io's `eventsource-stream` 0.2.3 (see the workspace
`Cargo.toml`, `[patch.crates-io]`) for one change, in `src/event_stream.rs`: a
byte order mark at the start of a stream is left out whole. Upstream left out
its first byte of three, which is not the start of a character, and panicked
(RUSTSEC-2026-0733). `rig-core` 0.42 reads every streamed answer with it, so a
model's server could end an answer that way. The fix is the one offered to
upstream in its pull request 10; no release has it.
`crates/jatayu-service-engines/tests/streams.rs` tests it through `rig-core`.

Left out of the copy: `examples/` and `tests/`, the tests in `src/`, which
need crates nothing else here does, and the entries for all of them in
`Cargo.toml`. The sources were also run through the workspace's
`rustfmt.toml`, so `cargo fmt --all -- --check` passes over them; compare with
upstream ignoring layout. Goes when `rig-core` is 0.47 or newer, which reads
streams without it.
