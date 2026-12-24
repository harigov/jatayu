//! Reading the commands a shell registers from its source. `build.rs`
//! declares them to Tauri from this, and the `acl` tests check the grants
//! against it, so the `invoke_handler` lists are the only lists of commands.

/// The commands an `invoke_handler` registers: the last path segment of each
/// line of the `generate_handler!` list in `source` that is not a comment.
/// Panics, failing the build, on a line that is anything else: a command read
/// wrong must not be declared wrong.
pub fn handler(source: &str, file: &str) -> Vec<String> {
    let after = "tauri::generate_handler![";
    let found = source.find(after).unwrap_or_else(|| panic!("{file} has no generate_handler!"));
    let list = &source[found + after.len()..];
    let list = &list[..list.find("])").expect("generate_handler! is not closed")];
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .map(|line| {
            let name = line.trim_end_matches(',').rsplit("::").next().unwrap_or_default();
            assert!(
                !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "{file}: {line:?} in generate_handler! is not one command"
            );
            name.to_string()
        })
        .collect()
}

/// The commands of `mobile` that `desktop` does not register: the phone's own.
pub fn phone_alone(desktop: &str, mobile: &str) -> Vec<String> {
    let desktop = handler(desktop, "desktop.rs");
    handler(mobile, "mobile.rs").into_iter().filter(|c| !desktop.contains(c)).collect()
}
