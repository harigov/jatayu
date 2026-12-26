//! Builds the frozen vaults `frozen_vault.rs` reads back.
//!
//! Run only on demand -- `#[ignore]`d, and gated by `JATAYU_WRITE_FIXTURE`
//! besides. A generation is written once: what it holds is what the build of
//! that day wrote, so the writer leaves a directory that is already there as
//! it is. What it produces is *today's* answer to "what
//! does a vault holding one of everything look like", frozen at the moment
//! this ran; see `docs/plans/architecture-refactor.md`, Phase 0.3, for why
//! that answer is the thing worth pinning.
//!
//! The generations are `fixtures/frozen`, and `fixtures/frozen-1.0`, which
//! also holds the kinds of record added since the first.
//!
//! To write a generation that is not there yet, and its golden dumps:
//!
//! ```sh
//! export CARGO_TARGET_DIR=$HOME/.cache/ed-refactor/t2
//! JATAYU_WRITE_FIXTURE=1 ./scripts/test.sh -p jatayu-vault --test fixture_writer -- --ignored
//! UPDATE_SURFACE=1 ./scripts/test.sh -p jatayu-vault --test frozen_vault
//! ```
//!
//! Read both diffs. Per the plan's "one rule": on any branch other than the
//! one adding a *new* record kind to the vault, a diff here is not this
//! phase's to make.

mod support;

use jatayu_core::crypto::KdfParams;
use jatayu_core::{Vault, VaultConfig};
use std::path::{Path, PathBuf};
use support::fixture::{ENCRYPTED_PASSWORD, GEN_FROZEN, TS_FROZEN, build};

fn fixtures_dir(generation: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(generation)
}

/// Make a vault at a scratch path, `fill` it, and back it up --
/// checkpointed, `VACUUM INTO`'d, no `-wal`/`-shm` left over -- into `dest`.
/// See [`jatayu_core::Vault::backup`] for why that is the one path that
/// produces a clean, reopenable directory rather than a copy of files still
/// shared with a live connection.
fn freeze(dest: &Path, config: VaultConfig, fill: fn(&Vault)) {
    assert!(!dest.exists(), "{} is already written", dest.display());
    let scratch = tempfile::tempdir().unwrap();
    let vault = jatayu_vault::create(scratch.path(), config).unwrap();
    fill(&vault);

    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    vault.backup(dest).unwrap();
    // `Vault::backup`'s `VACUUM INTO` leaves nothing to clean up, but a
    // reader must never mistake this checked-in copy for something to open
    // in place -- see `frozen_vault.rs`, which always copies it into a
    // fresh temp directory first.
    assert!(!dest.join("store/jatayu.db-wal").exists());
    assert!(!dest.join("store/jatayu.db-shm").exists());
}

fn first(vault: &Vault) {
    build(vault, GEN_FROZEN, TS_FROZEN);
}

fn one_point_0(vault: &Vault) {
    build(vault, GEN_FROZEN, TS_FROZEN);
    support::since::build(vault);
}

#[test]
#[ignore = "writes the checked-in fixture; run on demand, see this file's own docs"]
fn write_the_frozen_fixtures() {
    if std::env::var("JATAYU_WRITE_FIXTURE").is_err() {
        eprintln!(
            "skipping: set JATAYU_WRITE_FIXTURE=1 to actually write a generation under \
             crates/jatayu-vault/tests/fixtures/"
        );
        return;
    }

    type Fill = fn(&Vault);
    let generations: [(&str, Fill); 2] = [("frozen", first), ("frozen-1.0", one_point_0)];
    let mut written = 0;
    for (generation, fill) in generations {
        let dir = fixtures_dir(generation);
        if dir.exists() {
            eprintln!("left as it is: {} is already written", dir.display());
            continue;
        }
        freeze(
            &dir.join("encrypted"),
            VaultConfig {
                password: Some(ENCRYPTED_PASSWORD.into()),
                kdf: KdfParams::insecure_fast(),
                ..Default::default()
            },
            fill,
        );
        freeze(&dir.join("plaintext"), VaultConfig { password: None, ..Default::default() }, fill);
        written += 1;
    }
    assert!(written > 0, "every generation is already written, and none is written over");
}
