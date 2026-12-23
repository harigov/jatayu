//! Which parts of the crate may depend on which.
//!
//! The record model -- what a task, a note or a routine is -- sits under
//! storage, the vault and the assistant's tools. All of it is one crate, so
//! the compiler allows a record module to name any of the three, and each
//! time one does the four become a single cycle that can no longer be read,
//! or split, a layer at a time. This reads `src/` and keeps those names out.
//!
//! It reads text, not the compiler's idea of the crate: `use` trees, paths
//! from `crate` or `super`, and the names `lib.rs` re-exports from storage
//! and the vault. Comments, strings and `#[cfg(test)]` items are left out.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// The files that are storage, the vault or the assistant, and so may name
/// them. A name ending in `/` is a folder.
const ALLOWED: &[&str] = &[
    "vault/",
    "store.rs",
    "store/",
    "agent/tools/",
    "brief.rs",
    "brief/",
    "dream.rs",
    // The crate root declares the three and re-exports from them.
    "lib.rs",
];

/// Files outside [`ALLOWED`] that name one of the three today, each with why.
/// A line that is no longer true fails the test, so the list only shrinks
/// unless somebody adds to it on purpose.
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    (
        "agent/onscreen.rs",
        "agent::tools",
        "part of the assistant: it describes the record on screen on the same terms a tool \
         would have read it",
    ),
    (
        "backup.rs",
        "vault",
        "the keys a backup is sealed under come out of the vault's header, and a restore has \
         nothing else to start from",
    ),
    (
        "period_numbers.rs",
        "store",
        "part of the assistant: it counts what happened in a period by querying the vault, \
         for briefs and plans",
    ),
    (
        "period_numbers.rs",
        "vault",
        "part of the assistant: it counts what happened in a period by querying the vault, \
         for briefs and plans",
    ),
    (
        "testing.rs",
        "store",
        "the in-memory store the tests use; only built for tests and the `testing` feature",
    ),
];

#[test]
fn records_do_not_depend_on_storage_the_vault_or_the_tools() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let exported = root_exports(&code_of(&src.join("lib.rs")));
    assert!(exported.contains(&("vault", "Vault".to_string())), "lib.rs was not understood");

    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files.sort();

    // A module declared `#[cfg(test)] mod x;` is test code in its own file.
    let mut test_only = HashSet::new();
    let mut sources = Vec::new();
    for file in &files {
        let (code, modules) = without_tests(&code_of(file));
        for name in modules {
            let dir = child_dir(file);
            test_only.insert(dir.join(format!("{name}.rs")));
            test_only.insert(dir.join(name).join("mod.rs"));
        }
        sources.push((file, code));
    }

    let mut found = BTreeSet::new();
    for (file, code) in sources {
        let name = file.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let allowed =
            ALLOWED.iter().any(|a| if a.ends_with('/') { name.starts_with(a) } else { name == *a });
        if allowed || test_only.contains(file) {
            continue;
        }
        for target in named(&code, &module_of(&name), &exported) {
            found.insert((name.clone(), target));
        }
    }

    let listed: BTreeSet<(String, &str)> =
        EXCEPTIONS.iter().map(|(file, target, _)| (file.to_string(), *target)).collect();
    let new: Vec<String> = found
        .difference(&listed)
        .map(|(file, target)| format!("  src/{file} names crate::{target}"))
        .collect();
    let gone: Vec<String> = listed
        .difference(&found)
        .map(|(file, target)| format!("  src/{file} no longer names crate::{target}"))
        .collect();

    assert!(
        new.is_empty(),
        "\nRecord modules must not depend on storage (crate::store), the vault \
         (crate::vault) or the assistant's tools (crate::agent::tools) outside \
         test code:\n{}\n\nPut what is needed beside the records instead (as \
         domain.rs, record/aad.rs, brief/spec.rs and backup/settings.rs do), or \
         move the code that needs the vault into vault/. If the file really \
         belongs above the records, add it to EXCEPTIONS in tests/layering.rs \
         with the reason.\n",
        new.join("\n")
    );
    assert!(
        gone.is_empty(),
        "\nThese exceptions are no longer needed. Take them out of EXCEPTIONS in \
         tests/layering.rs, so the dependency does not come back unnoticed:\n{}\n",
        gone.join("\n")
    );
}

#[test]
fn the_reader_sees_what_it_should_and_nothing_else() {
    let exported =
        root_exports("pub use vault::{Vault, VaultConfig};\npub use store::JournalStore;");
    let see = |module: &[&str], source: &str| {
        let (code, _) = without_tests(&strip(source));
        let module: Vec<String> = module.iter().map(|s| s.to_string()).collect();
        named(&code, &module, &exported).into_iter().collect::<Vec<_>>()
    };

    assert_eq!(see(&["task"], "use crate::vault::Vault;"), ["vault"]);
    assert_eq!(see(&["task"], "use crate::{Error, store::notes::note_aad};"), ["store"]);
    assert_eq!(see(&["task"], "use crate::{\n    Vault,\n};"), ["vault"]);
    assert_eq!(see(&["task"], "fn f(s: &dyn crate::JournalStore) {}"), ["store"]);
    assert_eq!(see(&["agent", "desk"], "use super::tools::Domain;"), ["agent::tools"]);
    assert_eq!(see(&["agent", "desk"], "use crate::agent::{Memory, tools};"), ["agent::tools"]);
    assert_eq!(see(&["agent"], "fn f() { tools::find(x); }"), ["agent::tools"]);

    let quiet = "
        //! See [`crate::vault::Vault`].
        /* crate::store /* nested */ crate::store */
        const A: &str = \"crate::vault\";
        const B: &str = r#\"crate::store \"quoted\" \"#;
        const C: char = '\"';
        use crate::storefront::Thing;
        #[cfg(test)]
        use crate::vault::Vault;
        #[cfg(test)]
        mod tests {
            use crate::{store::JournalStore, vault::Vault};
            fn f() { let _ = '}'; }
        }
    ";
    assert_eq!(see(&["task"], quiet), [""; 0]);
    assert_eq!(see(&["task"], "#[cfg(test)]\nfn f() {}\nuse crate::vault::Vault;"), ["vault"]);
}

// ---- reading ----------------------------------------------------------------

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn code_of(file: &Path) -> String {
    strip(&std::fs::read_to_string(file).unwrap())
}

/// The folder a file's own child modules live in.
fn child_dir(file: &Path) -> PathBuf {
    match file.file_stem().and_then(|s| s.to_str()) {
        Some("mod" | "lib") => file.parent().unwrap().to_path_buf(),
        _ => file.with_extension(""),
    }
}

/// `agent/onscreen.rs` is the module `agent::onscreen`.
fn module_of(name: &str) -> Vec<String> {
    let mut parts: Vec<String> =
        name.trim_end_matches(".rs").split('/').map(str::to_string).collect();
    if parts.last().is_some_and(|p| p == "mod") {
        parts.pop();
    }
    parts
}

/// The source with comments gone and every string and character emptied, so
/// that nothing written in one is read as a path or counted as a brace.
fn strip(source: &str) -> String {
    let c: Vec<char> = source.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if at(i) == '/' && at(i + 1) == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if at(i) == '/' && at(i + 1) == '*' {
            let mut depth = 1;
            i += 2;
            while i < c.len() && depth > 0 {
                if at(i) == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 1;
                } else if at(i) == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 1;
                }
                i += 1;
            }
            out.push(' ');
        } else if at(i) == 'r' && (at(i + 1) == '"' || (at(i + 1) == '#' && at(i + 2) != 'r')) {
            let mut hashes = 0;
            while at(i + 1 + hashes) == '#' {
                hashes += 1;
            }
            if at(i + 1 + hashes) != '"' {
                out.push('r');
                i += 1;
                continue;
            }
            i += 2 + hashes;
            while i < c.len() && !(c[i] == '"' && (1..=hashes).all(|h| at(i + h) == '#')) {
                i += 1;
            }
            i += 1 + hashes;
            out.push_str("\"\"");
        } else if at(i) == '"' {
            i += 1;
            while i < c.len() && c[i] != '"' {
                i += if c[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            out.push_str("\"\"");
        } else if at(i) == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            i += 2;
            while i < c.len() && c[i] != '\'' {
                i += 1;
            }
            i += 1;
            out.push_str("' '");
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// The code with every `#[cfg(test)]` item taken out, and the names of the
/// test modules it keeps in other files.
fn without_tests(code: &str) -> (String, Vec<String>) {
    let mut kept = String::new();
    let mut modules = Vec::new();
    let mut rest = code;
    while let Some(start) = rest.find("#[cfg(test)]") {
        kept.push_str(&rest[..start]);
        let mut item = rest[start + "#[cfg(test)]".len()..].trim_start();
        while item.starts_with("#[") {
            item = item[after_block(item, '[', ']')..].trim_start();
        }
        let words: Vec<&str> = item
            .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .filter(|w| !w.is_empty())
            .take(4)
            .collect();
        // A `use` tree's braces are not a body.
        let head = item.split('{').next().unwrap_or(item);
        let is_use = head.split_whitespace().any(|w| w == "use") && !head.contains(';');
        let mut depth = 0;
        let mut end = item.len();
        for (i, ch) in item.char_indices() {
            match ch {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '{' if is_use => depth += 1,
                '}' if is_use => depth -= 1,
                '{' if depth == 0 => {
                    end = i + after_block(&item[i..], '{', '}');
                    break;
                }
                ';' if depth == 0 => {
                    end = i + 1;
                    if let Some(at) = words.iter().position(|w| *w == "mod") {
                        modules.extend(words.get(at + 1).map(|w| w.to_string()));
                    }
                    break;
                }
                _ => {}
            }
        }
        rest = &item[end..];
    }
    kept.push_str(rest);
    (kept, modules)
}

/// The length of `text` up to and including the `close` that matches the
/// first `open` in it.
fn after_block(text: &str, open: char, close: char) -> usize {
    let mut depth = 0;
    for (i, ch) in text.char_indices() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return i + ch.len_utf8();
            }
        }
    }
    text.len()
}

/// Words, and the punctuation a path or a `use` tree is made of.
fn tokens(code: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut chars = code.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_alphanumeric() || ch == '_' {
            word.push(ch);
            continue;
        }
        if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        if ch == ':' && chars.peek() == Some(&':') {
            chars.next();
            out.push("::".into());
        } else if !ch.is_whitespace() {
            out.push(ch.to_string());
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// Every path written from `i`, one for each leaf where it opens into a `use`
/// tree. Leaves `i` after it.
fn paths(t: &[String], i: &mut usize, prefix: &[String], out: &mut Vec<Vec<String>>) {
    let mut path = prefix.to_vec();
    while let Some(token) = t.get(*i) {
        if token == "{" {
            *i += 1;
            while t.get(*i).is_some_and(|x| x != "}") {
                let before = *i;
                paths(t, i, &path, out);
                if t.get(*i).is_some_and(|x| x == ",") || *i == before {
                    *i += 1;
                }
            }
            *i += 1;
            return;
        }
        if !token.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_' || ch == '*') {
            break;
        }
        path.push(token.clone());
        *i += 1;
        if t.get(*i).is_some_and(|x| x == "as") {
            *i += 2;
        }
        if t.get(*i).is_none_or(|x| x != "::") {
            break;
        }
        *i += 1;
    }
    if path.len() > prefix.len() {
        out.push(path);
    }
}

/// What `lib.rs` re-exports from storage and the vault, as
/// `(which, name)`: `crate::Vault` is the vault by another name.
fn root_exports(lib: &str) -> HashSet<(&'static str, String)> {
    let t = tokens(lib);
    let mut out = HashSet::new();
    for start in 0..t.len() {
        if t[start] != "use" {
            continue;
        }
        let mut found = Vec::new();
        paths(&t, &mut (start + 1), &[], &mut found);
        for path in found {
            let which = match path[0].as_str() {
                "vault" => "vault",
                "store" => "store",
                _ => continue,
            };
            out.insert((which, path.last().unwrap().clone()));
        }
    }
    out
}

/// Which of the three `code`, the body of `module`, names.
fn named(
    code: &str,
    module: &[String],
    exported: &HashSet<(&'static str, String)>,
) -> BTreeSet<&'static str> {
    let t = tokens(code);
    let mut found = BTreeSet::new();
    let mut i = 0;
    while i < t.len() {
        // A child of `agent` can be written without saying whose it is.
        let bare_tools = module == ["agent"]
            && t[i] == "tools"
            && t.get(i + 1).is_some_and(|x| x == "::")
            && (i == 0 || t[i - 1] != "::");
        if !(t[i] == "crate" || t[i] == "super" || bare_tools) {
            i += 1;
            continue;
        }
        let mut written = Vec::new();
        let before = i;
        paths(&t, &mut i, &[], &mut written);
        i = i.max(before + 1);
        for path in written {
            let supers = path.iter().take_while(|p| *p == "super").count();
            let full: Vec<&str> = if path[0] == "crate" {
                path[1..].iter().map(String::as_str).collect()
            } else if supers > 0 {
                let base = &module[..module.len().saturating_sub(supers)];
                base.iter().chain(&path[supers..]).map(String::as_str).collect()
            } else {
                module.iter().chain(&path).map(String::as_str).collect()
            };
            match full.as_slice() {
                ["vault", ..] => drop(found.insert("vault")),
                ["store", ..] => drop(found.insert("store")),
                ["agent", "tools", ..] => drop(found.insert("agent::tools")),
                [name, ..] => found
                    .extend(exported.iter().filter(|(_, n)| n == name).map(|(which, _)| *which)),
                [] => {}
            }
        }
    }
    found
}
