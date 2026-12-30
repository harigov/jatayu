# Changelog

## 0.1.0, vendored for Jatayu

Copied from https://github.com/dkaraush/tinyasr at commit
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`. The files under `src/` are
upstream's, unchanged.

Vendored rather than depended on because the 0.1.0 on crates.io is still
licensed under the GPL, and a git dependency would clone 1.3 GB of models
beside the source.

Left out: `src/ffi.rs`, `src/lid/ffi.rs` and `include/`, the C interface
behind the `c-api` feature, which nothing here builds. `Cargo.toml` is cut to
an `rlib` with no release profile of its own, `README.md` is rewritten, and
`rustfmt.toml` keeps `cargo fmt --all` off upstream's layout.

Goes when a release on crates.io is licensed under Apache-2.0.
