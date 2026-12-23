//! The browser extension, kept in a folder that a browser loads it from.
//!
//! The app carries the extension's Chrome build. Settings puts it in a folder
//! in the person's home folder, once, and from then on each newer version of
//! the app brings that folder up to its own; the extension notices and
//! reloads itself (`extensions/browser/update.js`). Why it is done this way,
//! and what is promised about the folder: `docs/plans/extension-updates.md`.

use std::cmp::Reverse;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use jatayu_core::fsutil;
use jatayu_service::blocking;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::events::{Level, Notification};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

// `FILES`: every file of the extension but its manifest, by `build.rs`.
include!(concat!(env!("OUT_DIR"), "/browser_extension.rs"));

/// The manifest as it is written, for every browser.
const SOURCE: &str = include_str!("../../../extensions/browser/manifest.json");
const MANIFEST: &str = "manifest.json";
/// In the home folder and not hidden: a browser installed as a snap cannot
/// read a hidden folder there. Not in `~/Jatayu`, whose contents are Files.
const FOLDER: &str = "Jatayu browser extension";

/// How many versions stay besides this one and the one before it. A browser
/// can go on running an old one for days, with the drawer open.
const SPARE: usize = 3;

/// The key of the notice about new permissions.
pub const NOTICE_KEY: &str = "browser-extension";

/// A start is busy enough without this.
const SETTLE: Duration = Duration::from_secs(60);
const TRY_AGAIN: Duration = Duration::from_secs(10 * 60);

/// What Settings shows. Mirrors the TS `BrowserExtensionFolder`.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionFolder {
    path: String,
    state: State,
    /// The version in it, as a person reads it.
    version: Option<String>,
    /// The version this app would put there.
    offered: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum State {
    /// There is no such folder, or an empty one.
    None,
    Current,
    Older,
    Newer,
    /// A folder of that name with something else in it.
    Taken,
}

/// The manifest Chrome takes. `manifestFor` in `scripts/package-extension.mjs`
/// makes the same one for the release's zip.
fn chrome() -> Value {
    let mut manifest: Value =
        serde_json::from_str(SOURCE).expect("extensions/browser/manifest.json is JSON");
    manifest["background"] = json!({ "service_worker": manifest["background"]["service_worker"] });
    if let Some(keys) = manifest.as_object_mut() {
        keys.remove("sidebar_action");
        keys.remove("browser_specific_settings");
    }
    manifest
}

/// The folder inside ours that this version's files are in: its number, and
/// eight digits of what is in it. A running extension reads its own files
/// from the disk, so a version never gets another one's place, whatever its
/// number says.
static EDITION: LazyLock<String> = LazyLock::new(|| {
    let mut hash = Sha256::new();
    for (name, bytes) in FILES.iter().copied().chain([(MANIFEST, SOURCE.as_bytes())]) {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let digits: String = hash.finalize().iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("{}-{digits}", chrome()["version"].as_str().unwrap_or("0"))
});

/// Whether `name` is one [`EDITION`] makes.
fn is_edition(name: &str) -> bool {
    name.rsplit_once('-').is_some_and(|(version, digits)| {
        digits.len() == 8
            && digits.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            && version.split('.').all(|part| part.parse::<u32>().is_ok())
    })
}

/// The manifest as it goes in the folder: Chrome's, with every file it names
/// in this version's folder.
fn manifest() -> Value {
    fn place(value: &mut Value) {
        match value {
            Value::String(name) if FILES.iter().any(|(file, _)| file == name) => {
                *name = format!("{}/{name}", *EDITION);
            }
            Value::Array(values) => values.iter_mut().for_each(place),
            Value::Object(values) => values.values_mut().for_each(place),
            _ => {}
        }
    }
    let mut manifest = chrome();
    place(&mut manifest);
    manifest
}

/// The version's folder a manifest points at.
fn edition_of(manifest: &Value) -> Option<&str> {
    let (folder, _) = manifest["background"]["service_worker"].as_str()?.split_once('/')?;
    is_edition(folder).then_some(folder)
}

fn folder() -> CommandResult<PathBuf> {
    // The home folder as Files finds it, which in a test is not the person's.
    jatayu_core::files::disk::default_folder()
        .and_then(|files| Some(files.parent()?.join(FOLDER)))
        .ok_or_else(|| CommandError::new(codes::IO, "This computer has no home folder."))
}

/// Whose a folder is, by what is in it.
enum Found {
    Nothing,
    /// With its manifest; `None` when that is missing or damaged.
    Ours(Option<Value>),
    Other,
}

fn find(dir: &Path) -> Found {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Found::Nothing,
        Err(_) => return Found::Other,
    };
    let there = fs::read(dir.join(MANIFEST)).ok();
    if let Some(there) = there.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) {
        // By its name alone: a later version may be made of other files.
        let same = there["name"] == manifest()["name"];
        return if same { Found::Ours(Some(there)) } else { Found::Other };
    }
    // No manifest to go by: the first one may have been cut off.
    let mut empty = true;
    for entry in entries {
        empty = false;
        let known = |name: &str| {
            is_edition(name) || name == MANIFEST || name.starts_with(".manifest.json.")
        };
        if !entry.is_ok_and(|entry| entry.file_name().to_str().is_some_and(known)) {
            return Found::Other;
        }
    }
    if empty { Found::Nothing } else { Found::Ours(None) }
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

fn holds(path: &Path, bytes: &[u8]) -> bool {
    fs::read(path).is_ok_and(|on_disk| on_disk == bytes)
}

/// Where a folder of ours stands against this app's version.
fn standing(dir: &Path, there: Option<&Value>) -> State {
    let ours = manifest();
    let version = |manifest: &Value| numbers(manifest["version"].as_str().unwrap_or(""));
    if there.is_some_and(|there| version(there) > version(&ours)) {
        return State::Newer;
    }
    // By content, so that a version cut off half way is finished.
    let files = dir.join(&*EDITION);
    if there == Some(&ours) && FILES.iter().all(|(name, bytes)| holds(&files.join(name), bytes)) {
        State::Current
    } else {
        State::Older
    }
}

fn words(manifest: &Value) -> Option<String> {
    let version = manifest["version_name"].as_str().or(manifest["version"].as_str())?;
    Some(version.to_string())
}

fn describe(dir: &Path) -> ExtensionFolder {
    let (state, version) = match find(dir) {
        Found::Nothing => (State::None, None),
        Found::Other => (State::Taken, None),
        Found::Ours(there) => (standing(dir, there.as_ref()), there.as_ref().and_then(words)),
    };
    ExtensionFolder {
        path: dir.display().to_string(),
        state,
        version,
        offered: words(&manifest()).unwrap_or_default(),
    }
}

/// Put this app's version in `dir`, where `there` is the manifest of the one
/// it has. Answers what the extension may do that it could not before.
///
/// The files go into a folder of their own, and are read back before the
/// manifest is made to point at them: until then the browser has the old
/// version, whole, and after it the new one.
fn put(dir: &Path, there: Option<&Value>) -> CommandResult<Vec<String>> {
    let failed = |path: &Path, e: std::io::Error| {
        CommandError::new(codes::IO, format!("{}: {e}", path.display()))
    };
    let files = dir.join(&*EDITION);
    for (name, bytes) in FILES {
        let path = files.join(name);
        if holds(&path, bytes) {
            continue;
        }
        let parent = path.parent().unwrap_or(&files);
        fs::create_dir_all(parent).map_err(|e| failed(parent, e))?;
        fsutil::write_atomic(&path, bytes, &fsutil::unique_tag())?;
        if !holds(&path, bytes) {
            let what = format!("{} did not keep what was written to it", path.display());
            return Err(CommandError::new(codes::IO, what));
        }
    }
    let ours = manifest();
    let text = format!("{ours:#}\n");
    fsutil::write_atomic(&dir.join(MANIFEST), text.as_bytes(), &fsutil::unique_tag())?;
    tidy(dir, there.and_then(edition_of));
    tracing::info!(version = %ours["version"], "the browser extension was put in its folder");
    Ok(there.map(|there| added(there, &ours)).unwrap_or_default())
}

/// Delete the versions that are long past: all but this one, the
/// one `before` it, and the [`SPARE`] newest others.
fn tidy(dir: &Path, before: Option<&str>) {
    let mut others: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        // Not through a link, which would not be ours.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_edition(name) && *name != *EDITION && Some(&**name) != before)
        .collect();
    others.sort_by_key(|name| Reverse(name.split_once('-').map(|(version, _)| numbers(version))));
    for name in others.iter().skip(SPARE) {
        if let Err(e) = fs::remove_dir_all(dir.join(name)) {
            tracing::warn!(error = %e, name, "an old version of the extension stays");
        }
    }
}

/// What `new` may do that `old` could not.
fn added(old: &Value, new: &Value) -> Vec<String> {
    fn allowed(manifest: &Value) -> Vec<&str> {
        let scripts = manifest["content_scripts"].as_array().into_iter().flatten();
        [&manifest["permissions"], &manifest["host_permissions"]]
            .into_iter()
            .chain(scripts.map(|script| &script["matches"]))
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    }
    let before = allowed(old);
    let mut added: Vec<String> = Vec::new();
    for name in allowed(new) {
        if !before.contains(&name) && !added.iter().any(|a| a == name) {
            added.push(name.to_string());
        }
    }
    added
}

/// Bring the folder up to this app's version if it is there, ours and older.
/// Answers as [`put`] does.
fn refresh(dir: &Path) -> CommandResult<Vec<String>> {
    match find(dir) {
        Found::Ours(there) if standing(dir, there.as_ref()) == State::Older => {
            put(dir, there.as_ref())
        }
        _ => Ok(Vec::new()),
    }
}

/// Bring the folder up to date, once the start is over with.
pub fn spawn(app: &AppHandle) {
    // A copy that was built and not installed must not take turns with the
    // installed one. (On a Mac every copy says it is bundled.)
    if cfg!(debug_assertions) || tauri::utils::platform::bundle_type().is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        let added = loop {
            match blocking(|| refresh(&folder()?)).await {
                Ok(added) => break added,
                // A full disk, or on Windows the browser reading the manifest.
                Err(e) => tracing::warn!(error = %e.message, "the browser extension's folder"),
            }
            tokio::time::sleep(TRY_AGAIN).await;
        };
        tell(&app, &added);
    });
}

/// A browser asks nothing when an extension in a folder wants more, so the
/// app says so.
fn tell(app: &AppHandle, added: &[String]) {
    if !added.is_empty()
        && let Some(sink) = crate::updates::notices(app)
    {
        sink.notify(notice(added));
    }
}

fn notice(added: &[String]) -> Notification {
    Notification::new(Level::Info, "The browser extension has new permissions")
        .body(format!(
            "The new version also uses: {}. Your browser does not ask about these.",
            added.join(", ")
        ))
        .for_user()
        .key(NOTICE_KEY)
}

#[tauri::command]
pub async fn browser_extension_folder() -> CommandResult<ExtensionFolder> {
    blocking(|| Ok(describe(&folder()?))).await
}

/// Put this app's version in the folder, making it if need be, whatever
/// version of ours is there.
#[tauri::command]
pub async fn browser_extension_install(app: AppHandle) -> CommandResult<ExtensionFolder> {
    let (folder, added) = blocking(|| {
        let dir = folder()?;
        let added = install(&dir)?;
        Ok((describe(&dir), added))
    })
    .await?;
    tell(&app, &added);
    Ok(folder)
}

fn install(dir: &Path) -> CommandResult<Vec<String>> {
    match find(dir) {
        Found::Nothing => put(dir, None),
        Found::Ours(there) => put(dir, there.as_ref()),
        Found::Other => Err(CommandError::new(
            codes::CONFLICT,
            format!("{} has other things in it. Move it, then try again.", dir.display()),
        )),
    }
}

#[tauri::command]
pub async fn browser_extension_reveal(app: AppHandle) -> CommandResult<()> {
    // A D-Bus round trip on Linux: not for the thread the window runs on.
    blocking(move || {
        app.opener()
            .open_path(folder()?.to_string_lossy().into_owned(), None::<&str>)
            .map_err(|e| CommandError::new(codes::IO, e.to_string()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(FOLDER);
        (home, dir)
    }

    /// Put an older version there: another number, other files, and a manifest
    /// that differs from ours as `change` says.
    fn older(dir: &Path, version: &str, change: impl FnOnce(&mut Value)) -> String {
        let edition = format!("{version}-0123abcd");
        fs::create_dir_all(dir.join(&edition)).unwrap();
        fs::write(dir.join(&edition).join("background.js"), version).unwrap();
        let mut there = chrome();
        there["version"] = json!(version);
        there["version_name"] = json!(format!("the {version}"));
        there["background"]["service_worker"] = json!(format!("{edition}/background.js"));
        change(&mut there);
        fs::write(dir.join(MANIFEST), there.to_string()).unwrap();
        edition
    }

    fn state(dir: &Path) -> State {
        describe(dir).state
    }

    #[test]
    fn it_is_put_there_once_asked_for_and_not_before() {
        let (_home, dir) = home();
        assert_eq!(refresh(&dir).unwrap(), Vec::<String>::new());
        assert!(!dir.exists(), "a refresh does not make the folder");
        assert_eq!(state(&dir), State::None);

        assert_eq!(install(&dir).unwrap(), Vec::<String>::new(), "all of it is new");
        let put = describe(&dir);
        assert_eq!(put.state, State::Current);
        assert_eq!(put.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(put.version, Some(put.offered));
        // Every file the manifest names is where it says.
        fn named(value: &Value, all: &mut Vec<String>) {
            match value {
                Value::String(text) if text.contains(&*EDITION) => all.push(text.clone()),
                Value::Array(values) => values.iter().for_each(|v| named(v, all)),
                Value::Object(values) => values.values().for_each(|v| named(v, all)),
                _ => {}
            }
        }
        let there: Value = serde_json::from_slice(&fs::read(dir.join(MANIFEST)).unwrap()).unwrap();
        let mut files = Vec::new();
        named(&there, &mut files);
        assert!(files.len() >= 10, "{files:?}");
        for file in files {
            assert!(dir.join(&file).is_file(), "{file}");
        }
        assert_eq!(edition_of(&there), Some(&**EDITION));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "a manifest and a folder");
    }

    #[test]
    fn an_older_one_is_brought_up_to_date_beside_the_one_that_may_be_running() {
        let (_home, dir) = home();
        // Ten is more than nine, which text would deny.
        let old = ["0.9.9.10", "0.9.9.7", "0.9.9.9", "0.9.9.8", "0.9.9.6"]
            .map(|version| older(&dir, version, |_| ()));
        let last = older(&dir, "0.9.9.2", |_| ());
        fs::write(dir.join("notes.txt"), "the person's own").unwrap();
        fs::create_dir(dir.join("backup-2026")).unwrap();
        assert_eq!(state(&dir), State::Older);
        assert_eq!(describe(&dir).version.as_deref(), Some("the 0.9.9.2"));

        assert_eq!(refresh(&dir).unwrap(), Vec::<String>::new());
        assert_eq!(state(&dir), State::Current);
        let kept = fs::read(dir.join(last).join("background.js")).unwrap();
        assert_eq!(kept, b"0.9.9.2", "what a browser may be running is not touched");
        let stay = old.map(|edition| dir.join(edition).exists());
        assert_eq!(stay, [true, false, true, true, false], "and the newest three others");
        assert!(dir.join("notes.txt").exists() && dir.join("backup-2026").exists());
    }

    #[test]
    fn one_from_the_release_page_is_taken_over() {
        let (_home, dir) = home();
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(MANIFEST), chrome().to_string()).unwrap();
        fs::write(dir.join("background.js"), "flat").unwrap();
        assert_eq!(state(&dir), State::Older);
        refresh(&dir).unwrap();
        assert_eq!(state(&dir), State::Current);
        assert_eq!(fs::read(dir.join("background.js")).unwrap(), b"flat");
    }

    #[test]
    fn one_that_was_cut_off_is_finished() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        // Our version by its number, and not by what is in it.
        fs::write(dir.join(&*EDITION).join("lib.js"), "").unwrap();
        assert_eq!(state(&dir), State::Older);
        refresh(&dir).unwrap();
        assert_eq!(state(&dir), State::Current);
        // A manifest that is damaged, and one that never came.
        fs::write(dir.join(MANIFEST), "{ \"name\": \"Jat").unwrap();
        assert_eq!(describe(&dir).version, None);
        refresh(&dir).unwrap();
        assert_eq!(state(&dir), State::Current);
        fs::remove_file(dir.join(MANIFEST)).unwrap();
        fs::write(dir.join(".manifest.json.7-1.tmp"), "").unwrap();
        refresh(&dir).unwrap();
        assert_eq!(state(&dir), State::Current);
    }

    #[test]
    fn a_newer_one_is_left_alone_until_the_button_is_pressed() {
        let (_home, dir) = home();
        let last = numbers(chrome()["version"].as_str().unwrap()).last().unwrap() + 100;
        let later = older(&dir, &format!("1.0.0.{last}"), |_| ());
        assert_eq!(state(&dir), State::Newer);
        refresh(&dir).unwrap();
        assert_eq!(state(&dir), State::Newer);
        assert!(!dir.join(&*EDITION).exists());
        install(&dir).unwrap();
        assert_eq!(state(&dir), State::Current);
        assert!(dir.join(later).exists());
    }

    #[test]
    fn somebody_elses_folder_is_not_touched() {
        for (name, text) in [
            ("notes.txt", "mine"),
            (MANIFEST, r#"{ "name": "Other", "version": "0.1" }"#),
            // Nothing in it says whose this is.
            (MANIFEST, "[]"),
        ] {
            let (_home, dir) = home();
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join(name), text).unwrap();
            assert_eq!(state(&dir), State::Taken, "{text}");
            refresh(&dir).unwrap();
            assert_eq!(install(&dir).unwrap_err().code, codes::CONFLICT);
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), text);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        // An empty one may be used, and a file is not a folder.
        let (_home, dir) = home();
        fs::create_dir(&dir).unwrap();
        assert_eq!(state(&dir), State::None);
        fs::remove_dir(&dir).unwrap();
        fs::write(&dir, "a file").unwrap();
        assert_eq!(state(&dir), State::Taken);
    }

    #[test]
    fn a_version_that_cannot_be_written_leaves_the_old_one_whole() {
        let (_home, dir) = home();
        older(&dir, "0.9", |_| ());
        let before = fs::read(dir.join(MANIFEST)).unwrap();
        // A file where the new version's folder is to be.
        fs::write(dir.join(&*EDITION), "in the way").unwrap();
        refresh(&dir).unwrap_err();
        assert_eq!(fs::read(dir.join(MANIFEST)).unwrap(), before);
        assert_eq!(state(&dir), State::Older);
    }

    #[test]
    fn only_a_versions_folder_has_a_versions_name() {
        assert!(is_edition(&EDITION), "{}", *EDITION);
        assert!(is_edition("1.0.0.14-00ff12ab"));
        for name in ["1.0.0.14", "backup-20261223", "1.0-00FF12AB", "-00ff12ab", "1.0-00ff12a"] {
            assert!(!is_edition(name), "{name}");
        }
    }

    #[test]
    fn new_permissions_are_named() {
        let (_home, dir) = home();
        let less = |m: &mut Value| {
            m["permissions"] = json!(["tabs", "idle", "storage", "alarms", "debugger"]);
            m["host_permissions"] = json!(["http://127.0.0.1/*"]);
        };
        older(&dir, "0.9", less);
        let added = refresh(&dir).unwrap();
        // The button says so too: a refresh after it has nothing left to say.
        older(&dir, "0.9", less);
        assert_eq!(install(&dir).unwrap(), added);
        assert!(added.contains(&"sidePanel".to_string()), "{added:?}");
        assert!(added.contains(&"http://localhost/*".to_string()), "{added:?}");
        assert!(!added.contains(&"tabs".to_string()), "{added:?}");
        assert!(!added.contains(&"debugger".to_string()), "{added:?}");
        let said = notice(&["history".into(), "https://*/*".into()]);
        assert!(said.body.unwrap().contains("history, https://*/*"));

        let old = json!({});
        let new = json!({ "content_scripts": [{ "matches": ["https://a.example/*"] }] });
        assert_eq!(super::added(&old, &new), ["https://a.example/*"]);
    }

    /// The zip on the release page and the folder are the same extension.
    /// The packager is a node script, so this needs node, as CI has.
    #[test]
    fn the_folder_is_what_the_release_packs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = tempfile::tempdir().unwrap();
        let packed = std::process::Command::new("node")
            .arg(root.join("scripts/package-extension.mjs"))
            .args(["--browsers", "chrome", "--no-zip", "--out"])
            .arg(out.path())
            .output();
        let packed = match packed {
            Ok(packed) => packed,
            Err(e) => return eprintln!("not compared with the packager: node: {e}"),
        };
        assert!(packed.status.success(), "{}", String::from_utf8_lossy(&packed.stderr));

        fn names(dir: &Path, under: &str, all: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
                let name = format!("{under}{}", entry.file_name().to_str().unwrap());
                if entry.path().is_dir() {
                    names(&entry.path(), &format!("{name}/"), all);
                } else {
                    all.push(name);
                }
            }
        }
        let chrome_dir = out.path().join("chrome");
        let mut there = Vec::new();
        names(&chrome_dir, "", &mut there);
        there.sort();
        let mut ours: Vec<_> = FILES.iter().map(|(name, _)| name.to_string()).collect();
        ours.push(MANIFEST.to_string());
        ours.sort();
        assert_eq!(ours, there);
        for (name, bytes) in FILES {
            assert_eq!(&fs::read(chrome_dir.join(name)).unwrap(), bytes, "{name}");
        }
        let packed: Value =
            serde_json::from_slice(&fs::read(chrome_dir.join(MANIFEST)).unwrap()).unwrap();
        assert_eq!(chrome(), packed);
    }
}
