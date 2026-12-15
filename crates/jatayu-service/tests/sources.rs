//! Every `jatayu-source-*` crate reaches nothing but the `Net` it is handed.
//!
//! The host's half of the guarantee `jatayu-sources` states, checked from
//! outside the source so a source cannot loosen it in its own tree:
//!
//! - It depends only on the contract and on [`ALLOWED`]: plain libraries with
//!   no network, file system or runtime of their own. A source that needs
//!   another has it added here, on purpose, in review.
//! - Its code names none of [`FORBIDDEN`]: the file system, sockets,
//!   processes, the environment, the operating system, `unsafe`, another
//!   file's code.
//! - It forbids `unsafe` itself, and carries the `clippy.toml` that makes
//!   clippy say the same at the line.
//!
//! This guards against mistakes, not malice: a crate built into the
//! application runs with its rights. A source from someone else waits for
//! the plugin boundary, where the same rules are the host's to keep.

use std::path::{Path, PathBuf};

/// What a source may depend on besides `jatayu-sources`.
const ALLOWED: &[&str] = &["jatayu-sources", "serde", "serde_json", "jiff", "sha2"];

/// What a source's code may not say, whitespace removed.
const FORBIDDEN: &[&str] = &[
    "std::fs",
    "std::net",
    "std::process",
    "std::env",
    "std::os",
    "core::arch",
    "externcrate",
    "#[path",
    "include!(",
    "#[link",
    "#[no_mangle",
    "#[unsafe(",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Every `jatayu-source-*` package in the workspace, with its directory and
/// its normal (not dev or build) dependencies.
fn sources() -> Vec<(String, PathBuf, Vec<String>, usize)> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = std::process::Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
        .current_dir(workspace())
        .output()
        .expect("cargo metadata runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"].as_str().unwrap().starts_with("jatayu-source-"))
        .map(|p| {
            let dir = Path::new(p["manifest_path"].as_str().unwrap()).parent().unwrap();
            let deps = p["dependencies"].as_array().unwrap();
            let normal: Vec<String> = deps
                .iter()
                .filter(|d| d["kind"].is_null())
                .map(|d| d["name"].as_str().unwrap().to_string())
                .collect();
            let build = deps.iter().filter(|d| d["kind"] == "build").count();
            (p["name"].as_str().unwrap().to_string(), dir.to_path_buf(), normal, build)
        })
        .collect()
}

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// What `code` says that it may not, as `(line, what)`.
fn forbidden_in(code: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (n, line) in code.lines().enumerate() {
        let tight: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        for word in FORBIDDEN {
            if tight.contains(word) {
                found.push((n + 1, word.to_string()));
            }
        }
        // `use std::{fs, ...}` names a module without `std::fs`.
        if let Some(group) = tight.split("std::{").nth(1) {
            let group = group.split('}').next().unwrap_or("");
            for module in ["fs", "net", "process", "env", "os"] {
                if group.split([',', ':']).any(|part| part == module) {
                    found.push((n + 1, format!("std::{{{module}}}")));
                }
            }
        }
        // `unsafe` anywhere but in forbidding it.
        let words = line.split(|c: char| !(c.is_alphanumeric() || c == '_'));
        if words.clone().any(|w| w == "unsafe") {
            found.push((n + 1, "unsafe".into()));
        }
    }
    found
}

#[test]
fn there_is_a_source_to_check() {
    let names: Vec<String> = sources().into_iter().map(|(name, ..)| name).collect();
    assert!(names.contains(&"jatayu-source-libre".to_string()), "{names:?}");
}

#[test]
fn a_source_depends_only_on_the_contract_and_plain_libraries() {
    for (name, _, deps, build) in sources() {
        assert!(
            deps.contains(&"jatayu-sources".to_string()),
            "{name} is not written to the contract"
        );
        let stray: Vec<&String> = deps.iter().filter(|d| !ALLOWED.contains(&d.as_str())).collect();
        assert!(
            stray.is_empty(),
            "{name} depends on {stray:?}. A source may depend only on {ALLOWED:?}; \
             add to that list in review if a plain library is needed."
        );
        assert_eq!(build, 0, "{name} has build dependencies: a build script runs as you");
    }
}

#[test]
fn a_source_s_code_reaches_nothing_but_net() {
    for (name, dir, ..) in sources() {
        assert!(!dir.join("build.rs").exists(), "{name} has a build script");
        let mut files = Vec::new();
        rust_files(&dir.join("src"), &mut files);
        assert!(!files.is_empty(), "{name} has no code");
        let mut found = Vec::new();
        for file in &files {
            let code = std::fs::read_to_string(file).unwrap();
            for (line, what) in forbidden_in(&code) {
                found
                    .push(format!("{}:{line}: {what}", file.strip_prefix(&dir).unwrap().display()));
            }
        }
        assert!(found.is_empty(), "{name} says what a source may not:\n{}", found.join("\n"));
    }
}

#[test]
fn a_source_forbids_unsafe_and_carries_the_clippy_bans() {
    for (name, dir, ..) in sources() {
        let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
        assert!(lib.contains("#![forbid(unsafe_code)]"), "{name} does not forbid unsafe");
        let clippy = std::fs::read_to_string(dir.join("clippy.toml")).unwrap_or_default();
        for banned in
            ["std::fs::read", "std::net::TcpStream", "std::process::Command", "std::env::var"]
        {
            assert!(clippy.contains(banned), "{name}'s clippy.toml does not ban {banned}");
        }
    }
}

#[test]
fn the_scan_catches_what_it_is_for() {
    let caught = |code: &str| !forbidden_in(code).is_empty();
    assert!(caught("let f = std::fs::read(\"x\");"));
    assert!(caught("use std :: { io, fs };"));
    assert!(caught("use std::{collections::HashMap, net::TcpStream};"));
    assert!(caught("unsafe { *p }"));
    assert!(caught("extern crate libc;"));
    assert!(caught("include!(\"../../secret.rs\");"));
    assert!(!caught("#![forbid(unsafe_code)]"));
    assert!(!caught("use std::collections::BTreeMap;"));
    assert!(!caught("let fs = 3; // the plural of f"));
}
