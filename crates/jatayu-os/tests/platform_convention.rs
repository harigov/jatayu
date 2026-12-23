//! Keeps the platform convention: what one system does differently lives in
//! that system's own file, picked at one line, and feature code asks no
//! question about which system it is on. See "Platforms: the convention" in
//! `docs/plans/architecture-review.md`.
//!
//! It reads the source of every crate, as `jatayu-app`'s `acl` test reads the
//! shell's. It is here because this crate is where the convention starts and
//! is built by a plain `make test`.

use std::fs;
use std::path::{Path, PathBuf};

/// The files that ask which system this is outside a pick, how many times,
/// and why each is let. The count is exact, so that one more question in a
/// file already here is noticed, and so is one fewer.
const ALLOWED: &[(&str, usize, &str)] = &[
    ("jatayu-app/src/panel/place.rs", 1, "a function only the Linux panel window calls"),
    ("jatayu-mail/src/imap.rs", 2, "a socket option only Linux has"),
    ("jatayu-os/src/file/mod.rs", 2, "Windows' rules for names, compiled for its tests everywhere"),
    ("jatayu-os/src/machine.rs", 3, "three small modules written inline and picked there"),
    ("jatayu-relay/src/main.rs", 2, "the signal a Unix server is stopped with"),
    ("jatayu-service/src/backup/creds.rs", 1, "a value the logic is tested with both ways"),
    ("jatayu-service/src/documents/formats/mod.rs", 1, "a sentence only the Unix worker says"),
    ("jatayu-service/src/host/pages/mod.rs", 2, "which renderer a host has until told otherwise"),
    ("jatayu-service/src/local/decide.rs", 1, "called only by the Unix worker"),
    ("jatayu-service/src/local/files/sd_cli.rs", 4, "a table of downloads for each system"),
    ("jatayu-service/src/speech/local.rs", 2, "called only by the Unix worker"),
    ("jatayu-store-postgres/src/lib.rs", 1, "a kind of address only Unix has"),
];

/// The names a system's own file or folder has.
const SYSTEMS: &[&str] =
    &["linux", "macos", "windows", "unix", "android", "ios", "apple", "none", "other"];

/// What makes a `cfg` a question about the system.
const QUESTIONS: &[&str] = &["target_os", "target_family", "unix", "windows"];

const HOW: &str = "\
A question about which system this is does not belong in feature code. Put
what differs in a file for each system, with the same names and signatures in
each, and pick one where the feature is declared:

    #[cfg(target_os = \"linux\")]
    mod linux;
    #[cfg(target_os = \"linux\")]
    use linux as platform;

A question every crate asks belongs in jatayu-os. Only a `mod x;` or a `use`
may carry such a cfg. If neither will do, add the file to ALLOWED in
crates/jatayu-os/tests/platform_convention.rs, with its count and why.
See \"Platforms: the convention\" in docs/plans/architecture-review.md.";

#[test]
fn feature_code_does_not_ask_which_system_it_is_on() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("crates/");
    let mut sources = Vec::new();
    for member in fs::read_dir(crates).expect("crates/ can be read") {
        rust_files(&member.expect("a crate").path().join("src"), &mut sources);
    }
    sources.sort();
    assert!(sources.len() > 100, "the sources were not found under {}", crates.display());

    let mut wrong = Vec::new();
    let mut seen = Vec::new();
    for path in sources {
        let name = path.strip_prefix(crates).expect("under crates/").to_string_lossy();
        let name = name.replace('\\', "/");
        if is_a_systems_file(&name) {
            continue;
        }
        let lines = questions(&fs::read_to_string(&path).expect("a source file"));
        if lines.is_empty() {
            continue;
        }
        seen.push(name.clone());
        match ALLOWED.iter().find(|(allowed, ..)| *allowed == name) {
            Some((_, count, _)) if *count == lines.len() => {}
            Some((_, count, why)) => wrong.push(format!(
                "crates/{name}: asks {} times, at lines {lines:?}, and {count} are allowed ({why})",
                lines.len()
            )),
            None => wrong.push(format!("crates/{name}: asks at lines {lines:?}")),
        }
    }
    for (allowed, ..) in ALLOWED {
        if !seen.iter().any(|name| name == allowed) {
            wrong.push(format!("crates/{allowed}: is in ALLOWED and asks nothing now"));
        }
    }
    assert!(wrong.is_empty(), "\n{}\n\n{HOW}\n", wrong.join("\n"));
}

fn rust_files(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// Whether `name` is a system's own file, or is in a system's own folder.
fn is_a_systems_file(name: &str) -> bool {
    name.trim_end_matches(".rs").split('/').skip(2).any(|part| SYSTEMS.contains(&part))
}

/// The lines of `source` that ask which system this is, outside tests and
/// other than on a `mod x;` or a `use`.
fn questions(source: &str) -> Vec<usize> {
    let code = blanked(source);
    let line = |at: usize| code[..at].iter().filter(|&&b| b == b'\n').count() + 1;
    let mut lines = Vec::new();
    let mut at = 0;
    while at < code.len() {
        if code[at..].starts_with(b"#[") || code[at..].starts_with(b"#![") {
            // Every attribute on one thing, then the thing.
            let mut attributes = Vec::new();
            while code[at..].starts_with(b"#[") || code[at..].starts_with(b"#![") {
                let open = at + code[at..].iter().position(|&b| b == b'[').expect("just seen");
                let end = closing(&code, open);
                attributes.push((at, text(&code[open + 1..end])));
                at = skip_space(&code, end + 1);
            }
            if attributes.iter().any(|(_, a)| is_test_only(a)) {
                at = end_of_item(&code, at);
            } else if !is_a_pick(&code, at) {
                for (start, attribute) in &attributes {
                    if asks(predicate(attribute)) {
                        lines.push(line(*start));
                    }
                }
            }
        } else if code[at..].starts_with(b"cfg!(") && (at == 0 || !is_word(code[at - 1])) {
            let end = closing(&code, at + 4);
            if asks(&text(&code[at + 5..end])) {
                lines.push(line(at));
            }
            at = end;
        } else {
            at += 1;
        }
    }
    lines
}

/// `source` with its comments and the insides of its strings and characters
/// turned to spaces, so that what is left is code. Lines stay where they are.
fn blanked(source: &str) -> Vec<u8> {
    let s = source.as_bytes();
    let mut out = s.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for b in &mut out[from..to.min(s.len())] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    let find = |from: usize, what: &[u8]| {
        s[from..].windows(what.len()).position(|w| w == what).map_or(s.len(), |p| from + p)
    };
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(b"//") {
            let end = find(i, b"\n");
            blank(&mut out, i, end);
            i = end;
        } else if s[i..].starts_with(b"/*") {
            let (mut depth, mut j) = (1, i + 2);
            while j < s.len() && depth > 0 {
                if s[j..].starts_with(b"/*") {
                    (depth, j) = (depth + 1, j + 2);
                } else if s[j..].starts_with(b"*/") {
                    (depth, j) = (depth - 1, j + 2);
                } else {
                    j += 1;
                }
            }
            blank(&mut out, i, j);
            i = j;
        } else if s[i] == b'r'
            && (i == 0 || !is_word(s[i - 1]) || s[i - 1] == b'b' || s[i - 1] == b'c')
            && s[i + 1..].iter().find(|&&b| b != b'#') == Some(&b'"')
        {
            let hashes = s[i + 1..].iter().take_while(|&&b| b == b'#').count();
            let close = [b"\"".as_slice(), &b"#".repeat(hashes)].concat();
            let start = i + 2 + hashes;
            let end = find(start, &close);
            blank(&mut out, start, end);
            i = end + close.len();
        } else if s[i] == b'"' {
            let mut j = i + 1;
            while j < s.len() && s[j] != b'"' {
                j += if s[j] == b'\\' { 2 } else { 1 };
            }
            blank(&mut out, i + 1, j);
            i = j + 1;
        } else if s[i] == b'\'' {
            // A character, or else a lifetime, which has no closing quote.
            let end = if s.get(i + 1) == Some(&b'\\') {
                Some(find(i + 3, b"'"))
            } else {
                let width = source[i + 1..].chars().next().map_or(1, char::len_utf8);
                (s.get(i + 1 + width) == Some(&b'\'')).then_some(i + 1 + width)
            };
            match end {
                Some(end) => {
                    blank(&mut out, i + 1, end);
                    i = end + 1;
                }
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    out
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn skip_space(code: &[u8], mut at: usize) -> usize {
    while code.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// Where the bracket opened at `open` closes.
fn closing(code: &[u8], open: usize) -> usize {
    let mut depth = 0;
    for (i, &b) in code.iter().enumerate().skip(open) {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    code.len() - 1
}

/// Past the item at `at`: its `;`, or the brace that closes its body.
fn end_of_item(code: &[u8], mut at: usize) -> usize {
    // Open `<`s, whose commas end nothing.
    let mut angles = 0u32;
    while at < code.len() {
        match code[at] {
            b'(' | b'[' => at = closing(code, at),
            b'{' => return closing(code, at) + 1,
            b'<' => angles += 1,
            b'>' if !matches!(code[at - 1], b'-' | b'=') => angles = angles.saturating_sub(1),
            // A field or an arm ends at its comma, or where what holds it does.
            b';' => return at + 1,
            b',' if angles == 0 => return at + 1,
            b'}' => return at,
            _ => {}
        }
        at += 1;
    }
    at
}

/// Whether the item at `at` is a `mod x;` or a `use`, however visible.
fn is_a_pick(code: &[u8], at: usize) -> bool {
    let rest = text(&code[at..code.len().min(at + 200)]);
    let mut rest = rest.as_str();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if rest.starts_with('(') {
            rest = rest.split_once(')').map_or("", |(_, after)| after.trim_start());
        }
    }
    let a_module = |after: &str| {
        after.split_once(';').is_some_and(|(name, _)| name.trim().bytes().all(is_word))
    };
    rest.starts_with("use ") || rest.strip_prefix("mod ").is_some_and(a_module)
}

fn is_test_only(attribute: &str) -> bool {
    attribute == "test"
        || attribute.starts_with("tokio::test")
        || attribute == "cfg(test)"
        || attribute.starts_with("cfg(all(test,")
}

/// What a `cfg` or a `cfg_attr` asks; nothing for any other attribute, nor
/// for a `cfg_attr` that only quiets a lint, which changes nothing.
fn predicate(attribute: &str) -> &str {
    if let Some(inside) = attribute.strip_prefix("cfg(") {
        return inside;
    }
    let Some(inside) = attribute.strip_prefix("cfg_attr(") else { return "" };
    let mut depth = 0;
    let comma = inside.bytes().position(|b| {
        depth += i32::from(b == b'(') - i32::from(b == b')');
        b == b',' && depth == 0
    });
    let Some(comma) = comma else { return inside };
    let then = inside[comma + 1..].trim_start();
    let quiets = then.starts_with("allow(") || then.starts_with("expect(");
    if quiets { "" } else { &inside[..comma] }
}

fn asks(predicate: &str) -> bool {
    predicate
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|word| QUESTIONS.contains(&word))
}

#[test]
fn the_reading_finds_the_questions_and_nothing_else() {
    let source = r##"
        #[cfg(target_os = "linux")]
        mod linux;
        #[cfg(windows)]
        pub(crate) use windows as platform;
        // cfg!(unix) in a comment
        const A: &str = "cfg!(unix) #[cfg(unix)]";
        const B: &str = r#"#[cfg(unix)]"#;
        fn a<'x>(c: char) -> bool { c == '"' || cfg!(target_os = "macos") }
        #[cfg(unix)]
        fn b() {}
        #[cfg_attr(not(windows), allow(dead_code))]
        #[cfg_attr(unix, derive(Debug))]
        struct C {
            #[cfg(target_family = "wasm")]
            d: u8,
        }
        #[cfg_attr(mobile, windows_subsystem = "windows")]
        fn e() {}
        #[cfg(test)]
        fn f() -> Result<(), String> {
            cfg!(unix);
        }
        #[cfg(all(unix, not(test)))]
        mod g {}
    "##;
    assert_eq!(questions(source), [9, 10, 13, 15, 24]);
    assert!(is_a_systems_file("jatayu-app/src/desk/linux/apps.rs"));
    assert!(!is_a_systems_file("jatayu-app/src/desk/mod.rs"));
}
