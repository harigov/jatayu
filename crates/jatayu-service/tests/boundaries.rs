//! The boundaries this crate is being taken apart along, held by reading the
//! source. `jatayu-service` is too large to build or to follow as one thing,
//! and crates have been split off underneath it
//! (`crates/jatayu-service-*`). Nothing in the compiler stops the next change
//! from tying them back up, or from making the next split harder, so these do.
//!
//! - `Service` gets no more `impl` blocks and no more fields.
//! - `speech` and `local`, which are to be a crate, name no feature's module.
//! - A crate underneath depends on nothing above it.
//!
//! Plain file reading: no parser and no new dependency.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Inherent `impl Service` blocks in `src/`. Lower it when one goes.
const IMPL_SERVICE_BLOCKS: usize = 31;

/// Fields of `struct Service`. Lower it when one goes.
const SERVICE_FIELDS: usize = 46;

/// The modules `speech` and `local` may name: each other, and what is in a
/// crate underneath, or is to go into theirs (`decision`).
const BELOW_SPEECH: &[&str] = &[
    "speech",
    "local",
    "decision",
    // jatayu-service-base, under the names it has here. `host` is what the
    // host can do (`capabilities`), `pictures` the picture handling.
    "blocking",
    "ctx",
    "error",
    "events",
    "host",
    "http",
    "pictures",
    "retry",
    "scratch",
    "supervisor",
    "touched",
    // jatayu-service-infer and jatayu-service-engines.
    "infer",
    "llm",
    "quick",
    "sights",
    "textstream",
];

/// The files that still name something above: the module, and why. The list
/// only gets shorter. One that no longer applies fails the test until it is
/// taken out.
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    ("local/decide.rs", "mail", "the benchmark asks mail sorting's own question of its samples"),
    ("speech/access.rs", "service", "`impl Service`: commands, which stay in this crate"),
    ("speech/dictate.rs", "service", "`impl Service`: commands, which stay in this crate"),
    ("speech/expect.rs", "meeting", "the words to expect include the meeting's owner"),
    ("speech/expect.rs", "service", "`impl Service`: gathers the words from the open vault"),
    ("speech/owner.rs", "service", "`impl Service`: commands, which stay in this crate"),
    ("speech/ready.rs", "service", "`impl Service`: commands, which stay in this crate"),
    ("speech/recording.rs", "meeting", "asks the meeting pipeline which errors are worth a retry"),
    ("speech/render.rs", "service", "renders for the vault: takes `&Arc<Service>`"),
    ("speech/wake.rs", "service", "`impl Service`: commands, which stay in this crate"),
    ("speech/wake/spotted.rs", "service", "`impl Service`: commands, which stay in this crate"),
];

#[test]
fn service_gets_no_more_impl_blocks() {
    let found: Vec<String> = rust_files(&manifest_dir().join("src"))
        .into_iter()
        .flat_map(|path| {
            let code = blank(&read(&path));
            let blocks = code.lines().filter(|line| is_impl_service(line)).count();
            std::iter::repeat_n(path.display().to_string(), blocks)
        })
        .collect();
    assert!(
        found.len() <= IMPL_SERVICE_BLOCKS,
        "There are {} `impl Service` blocks and there may be at most {IMPL_SERVICE_BLOCKS}. \
         An inherent impl can never leave the crate that defines `Service`, so new feature code \
         is free functions taking `&Service` (or `&Arc<Service>`). Write yours that way rather \
         than raising the number. The blocks are in:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn service_gets_no_more_fields() {
    let code = blank(&read(&manifest_dir().join("src/service.rs")));
    let fields = service_fields(&code);
    assert!(!fields.is_empty(), "`pub struct Service` was not found in src/service.rs");
    assert!(
        fields.len() <= SERVICE_FIELDS,
        "`Service` has {} fields and may have at most {SERVICE_FIELDS}. State kept for a \
         person goes in `userstate.rs`, as a struct its own module owns, not in a new field of \
         `Service`. Put yours there rather than raising the number. The fields are: {}",
        fields.len(),
        fields.join(", ")
    );
}

#[test]
fn speech_and_local_name_no_feature() {
    let src = manifest_dir().join("src");
    let mut found = BTreeSet::new();
    for dir in ["speech", "local"] {
        for path in rust_files(&src.join(dir)) {
            let file = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            let code = without_tests(&blank(&read(&path)));
            for module in named_modules(&file, &code) {
                if !BELOW_SPEECH.contains(&module.as_str()) {
                    found.insert((file.clone(), module));
                }
            }
        }
    }
    let listed: BTreeSet<(String, String)> =
        EXCEPTIONS.iter().map(|(file, module, _)| (file.to_string(), module.to_string())).collect();
    let new: Vec<String> = found
        .difference(&listed)
        .map(|(file, module)| format!("src/{file} names crate::{module}"))
        .collect();
    let gone: Vec<String> = listed
        .difference(&found)
        .map(|(file, module)| format!("src/{file} no longer names crate::{module}"))
        .collect();
    assert!(
        new.is_empty(),
        "`speech` and `local` are to be a crate below the features, so outside their tests they \
         name no feature's module (meeting, mail, the assistant, news, `Service`). Have the \
         caller hand in what is needed, or move the thing down; do not add an exception.\n{}",
        new.join("\n")
    );
    assert!(
        gone.is_empty(),
        "An exception in tests/boundaries.rs no longer applies. Take it out of `EXCEPTIONS`, so \
         that it cannot come back.\n{}",
        gone.join("\n")
    );
}

#[test]
fn the_crates_underneath_depend_on_nothing_above() {
    let crates = manifest_dir().join("..");
    let mut seen = 0;
    for entry in std::fs::read_dir(&crates).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("jatayu-service-") {
            continue;
        }
        seen += 1;
        let manifest = read(&dir.join("Cargo.toml"));
        for above in ["jatayu-service", "jatayu-server", "jatayu-app"] {
            assert!(
                !depends_on(&manifest, above),
                "{name} depends on {above}. A `jatayu-service-*` crate is underneath the \
                 service: it may not depend on jatayu-service, jatayu-server or jatayu-app, \
                 in any dependency table. Move what it needs down, or have the caller hand it in."
            );
        }
    }
    assert!(seen >= 4, "found only {seen} crates underneath the service");
}

/// Whether a manifest names `package` in a dependency table, in any of the
/// ways one can be written.
fn depends_on(manifest: &str, package: &str) -> bool {
    manifest.lines().map(str::trim).filter(|line| !line.starts_with('#')).any(|line| {
        let key = line.split(['=', '.']).next().unwrap_or_default().trim().trim_matches('"');
        key == package
            || (line.starts_with('[') && line.ends_with(&format!(".{package}]")))
            || line.replace(' ', "").contains(&format!("package=\"{package}\""))
    })
}

fn is_impl_service(line: &str) -> bool {
    let line = line.replace("crate::service::", "").replace("service::", "");
    let Some(rest) = line.trim().strip_prefix("impl") else { return false };
    // Past the impl's own generics, if it has any.
    let rest = match rest.strip_prefix('<') {
        Some(generics) => generics.split_once("> ").map_or("", |(_, rest)| rest),
        None => rest,
    };
    let rest = rest.trim_start();
    rest.strip_prefix("Service")
        .is_some_and(|after| matches!(after.trim_start().chars().next(), None | Some('{' | 'w')))
}

/// The names of `pub struct Service`'s fields.
fn service_fields(code: &str) -> Vec<String> {
    code.lines()
        .skip_while(|line| !line.starts_with("pub struct Service {"))
        .skip(1)
        .take_while(|line| *line != "}")
        // A field starts at the first level of indentation; a long type that
        // wraps goes on further in.
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
        .filter_map(|line| {
            let (before, after) = line.split_once(':')?;
            (!after.starts_with(':')).then(|| before.split_whitespace().last().unwrap().to_string())
        })
        .collect()
}

/// The modules of this crate that `code`, the source of `file` (a path below
/// `src/`), names by `crate::` or by enough `super::`s to reach the root.
/// `crate::service::blocking` counts as `blocking`, which is the base's.
fn named_modules(file: &str, code: &str) -> Vec<String> {
    let code = code.replace("crate::service::blocking", "crate::blocking");
    // How many `super::`s from this file's module reach the crate root.
    let depth = file.trim_end_matches(".rs").trim_end_matches("/mod").split('/').count();
    let to_root = "super::".repeat(depth);
    let mut names = Vec::new();
    for root in ["crate::", to_root.as_str()] {
        for (at, _) in code.match_indices(root) {
            let rest = &code[at + root.len()..];
            match rest.strip_prefix('{') {
                Some(group) => names.extend(group_heads(group)),
                None => names.push(head(rest)),
            }
        }
    }
    // `use crate::service::{blocking}` is the base's as well.
    if code.contains("crate::service::{blocking}") {
        names.retain(|name| name != "service");
    }
    names.retain(|name| !name.is_empty() && name != "super");
    names
}

/// The identifier `text` starts with.
fn head(text: &str) -> String {
    text.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

/// The first segment of each path in a `{...}` group, given what follows its
/// opening brace.
fn group_heads(group: &str) -> Vec<String> {
    let mut heads = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, c) in group.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                heads.push(head(&group[start..at]));
                break;
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                heads.push(head(&group[start..at]));
                start = at + 1;
            }
            _ => {}
        }
    }
    heads
}

/// `source` with its comments and its string and character literals blanked,
/// line breaks kept: what is left can be searched and its braces counted.
fn blank(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = chars.clone();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut i = 0;
    while i < chars.len() {
        let end = match (at(i), at(i + 1)) {
            ('/', '/') => (i..chars.len()).find(|&j| at(j) == '\n').unwrap_or(chars.len()),
            ('/', '*') => {
                let (mut j, mut depth) = (i + 2, 1);
                while j < chars.len() && depth > 0 {
                    match (at(j), at(j + 1)) {
                        ('*', '/') => (depth, j) = (depth - 1, j + 2),
                        ('/', '*') => (depth, j) = (depth + 1, j + 2),
                        _ => j += 1,
                    }
                }
                j
            }
            // A raw string: `r"..."`, `r#"..."#`, with or without a `b`.
            ('r', '"' | '#') => {
                let hashes = (i + 1..chars.len()).take_while(|&j| at(j) == '#').count();
                if at(i + 1 + hashes) != '"' {
                    i += 1;
                    continue;
                }
                let closes = |j: usize| at(j) == '"' && (1..=hashes).all(|k| at(j + k) == '#');
                (i + hashes + 2..chars.len())
                    .find(|&j| closes(j))
                    .map_or(chars.len(), |j| j + hashes + 1)
            }
            ('"', _) => {
                let mut j = i + 1;
                while j < chars.len() && at(j) != '"' {
                    j += if at(j) == '\\' { 2 } else { 1 };
                }
                j + 1
            }
            // A character, not a lifetime.
            ('\'', '\\') => (i + 3..chars.len()).find(|&j| at(j) == '\'').map_or(i + 1, |j| j + 1),
            ('\'', _) if at(i + 2) == '\'' => i + 3,
            _ => {
                i += 1;
                continue;
            }
        };
        for c in &mut out[i..end.min(chars.len())] {
            if *c != '\n' {
                *c = ' ';
            }
        }
        i = end;
    }
    out.into_iter().collect()
}

/// Blanked code without what only a test build compiles.
fn without_tests(code: &str) -> String {
    let mut kept = String::new();
    let mut rest = code;
    while let Some(at) =
        ["#[cfg(test)]", "#[cfg(all(test"].iter().filter_map(|attribute| rest.find(attribute)).min()
    {
        kept.push_str(&rest[..at]);
        rest = &rest[at + item_len(&rest[at..])..];
    }
    kept.push_str(rest);
    kept
}

/// How long the item that `text` starts with is, attributes and all: up to
/// its `;` or `,`, or the end of its braced body.
fn item_len(text: &str) -> usize {
    let (mut round, mut braces) = (0_i32, 0_i32);
    // A comma ends a field or a variant, but not inside a signature.
    let declares =
        text.split(['{', ';']).next().unwrap_or_default().split_whitespace().any(|word| {
            matches!(word, "fn" | "impl" | "struct" | "enum" | "trait" | "mod" | "use")
        });
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' => round += 1,
            ')' | ']' => round -= 1,
            '{' => braces += 1,
            '}' => {
                braces -= 1;
                if braces == 0 && round == 0 {
                    return at + 1;
                }
            }
            ';' if round == 0 && braces == 0 => return at + 1,
            ',' if round == 0 && braces == 0 && !declares => return at + 1,
            _ => {}
        }
    }
    text.len()
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// The reading above, tried on a small source: a check that reads nothing
/// would pass for ever.
#[test]
fn the_reading_sees_what_it_should() {
    let source = r##"
use crate::{error::CommandResult, mail::{a, b}};
// crate::news in a comment
const S: &str = "crate::agent { ";
const R: &str = r#"crate::jobs " { "#;
fn f<'a>(x: &'a str) { let _ = ('{', crate::service::blocking, super::super::meeting::X); }
#[cfg(test)]
mod tests {
    use crate::health::Y;
}
#[cfg(test)]
pub(crate) fn g(a: u8, b: u8) { crate::money::z() }
"##;
    let code = without_tests(&blank(source));
    assert_eq!(named_modules("speech/a.rs", &code), ["error", "mail", "blocking", "meeting"]);
    assert!(is_impl_service("impl crate::service::Service {"));
    assert!(!is_impl_service("impl Default for Service {"));
    assert!(!is_impl_service("impl ServiceThing {"));
    let service = "pub struct Service {\n    a: u8,\n    pub(crate) b: std::sync::Mutex<\n        u8,\n    >,\n}\n";
    assert_eq!(service_fields(service), ["a", "b"]);
    assert!(depends_on("jatayu-service.workspace = true", "jatayu-service"));
    assert!(depends_on("[dev-dependencies.jatayu-app]", "jatayu-app"));
    assert!(!depends_on("jatayu-service-base.workspace = true", "jatayu-service"));
}
