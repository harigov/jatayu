//! The browser extension, kept in a folder that a browser loads it from.
//!
//! The app carries the extension's Chrome build. Settings puts it in a folder
//! in the person's home folder, once, and from then on each newer version of
//! the app brings that folder up to its own; the extension notices and
//! reloads itself (`extensions/browser/update.js`). Why it is done this way,
//! and what is promised about the folder: `docs/plans/extension-updates.md`.

use std::borrow::Cow;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jatayu_core::fsutil;
use jatayu_service::blocking;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::events::{Level, Notification};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

// `FILES`: every file of the extension but its manifest, by `build.rs`.
include!(concat!(env!("OUT_DIR"), "/browser_extension.rs"));

/// The manifest as it is written, for every browser.
const SOURCE: &str = include_str!("../../../extensions/browser/manifest.json");
const MANIFEST: &str = "manifest.json";
/// Where a version is written before it is moved into place.
const STAGED: &str = ".new";
/// In the home folder and not hidden: a browser installed as a snap cannot
/// read a hidden folder there. Not in `~/Jatayu`, whose contents are Files.
const FOLDER: &str = "Jatayu browser extension";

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
fn manifest() -> Value {
    let mut manifest: Value =
        serde_json::from_str(SOURCE).expect("extensions/browser/manifest.json is JSON");
    manifest["background"] = json!({ "service_worker": manifest["background"]["service_worker"] });
    if let Some(keys) = manifest.as_object_mut() {
        keys.remove("sidebar_action");
        keys.remove("browser_specific_settings");
    }
    manifest
}

/// Every file, the manifest last: a version is there once its manifest is.
fn shipped() -> Vec<(&'static str, Cow<'static, [u8]>)> {
    let manifest = format!("{:#}\n", manifest()).into_bytes();
    FILES
        .iter()
        .map(|(name, bytes)| (*name, Cow::Borrowed(*bytes)))
        .chain([(MANIFEST, Cow::Owned(manifest))])
        .collect()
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
    let shipped = shipped();
    let known = |name: &str| {
        name == STAGED || shipped.iter().any(|(file, _)| file.split('/').next() == Some(name))
    };
    let mut empty = true;
    for entry in entries {
        empty = false;
        if !entry.is_ok_and(|entry| entry.file_name().to_str().is_some_and(known)) {
            return Found::Other;
        }
    }
    if empty { Found::Nothing } else { Found::Ours(None) }
}

fn numbers(manifest: &Value) -> Vec<u32> {
    let version = manifest["version"].as_str().unwrap_or("");
    version.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// Where a folder of ours stands against this app's version.
fn standing(dir: &Path, there: Option<&Value>) -> State {
    if there.is_some_and(|there| numbers(there) > numbers(&manifest())) {
        return State::Newer;
    }
    // By content, so that a version cut off half way is finished.
    let same = |(name, bytes): &(&str, Cow<[u8]>)| {
        fs::read(dir.join(name)).is_ok_and(|on_disk| on_disk == **bytes)
    };
    if shipped().iter().all(same) { State::Current } else { State::Older }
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

/// Put this app's version in `dir`. All of it is on the disk and read back
/// before any of it is moved into place.
fn write(dir: &Path) -> CommandResult<()> {
    let failed = |path: &Path, e: std::io::Error| {
        CommandError::new(codes::IO, format!("{}: {e}", path.display()))
    };
    let staged = dir.join(STAGED);
    let put = || {
        let shipped = shipped();
        for (name, bytes) in &shipped {
            let path = staged.join(name);
            let parent = path.parent().unwrap_or(&staged);
            fs::create_dir_all(parent).map_err(|e| failed(parent, e))?;
            fsutil::write_atomic(&path, bytes, &fsutil::unique_tag())?;
            if fs::read(&path).map_err(|e| failed(&path, e))? != **bytes {
                return Err(CommandError::new(
                    codes::IO,
                    format!("{} did not keep what was written to it", path.display()),
                ));
            }
        }
        // A file that is no longer shipped stays: nothing loads it, and the
        // version still running in the browser may.
        for (name, _) in &shipped {
            let path = dir.join(name);
            let parent = path.parent().unwrap_or(dir);
            fs::create_dir_all(parent).map_err(|e| failed(parent, e))?;
            fs::rename(staged.join(name), &path).map_err(|e| failed(&path, e))?;
        }
        Ok(())
    };
    let done = put();
    let _ = fs::remove_dir_all(&staged);
    done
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
/// Answers what the extension may do that it could not before.
fn refresh(dir: &Path) -> CommandResult<Vec<String>> {
    let Found::Ours(there) = find(dir) else { return Ok(Vec::new()) };
    if standing(dir, there.as_ref()) != State::Older {
        return Ok(Vec::new());
    }
    write(dir)?;
    let ours = manifest();
    tracing::info!(version = %ours["version"], "the browser extension's folder was updated");
    Ok(there.map(|there| added(&there, &ours)).unwrap_or_default())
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
                // On Windows, the browser reading a file as it is replaced.
                Err(e) => tracing::warn!(error = %e.message, "the browser extension's folder"),
            }
            tokio::time::sleep(TRY_AGAIN).await;
        };
        if !added.is_empty()
            && let Some(sink) = crate::updates::notices(&app)
        {
            sink.notify(notice(&added));
        }
    });
}

/// A browser asks nothing when an extension in a folder wants more, so the
/// app says so.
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
pub async fn browser_extension_install() -> CommandResult<ExtensionFolder> {
    blocking(|| install(&folder()?)).await
}

fn install(dir: &Path) -> CommandResult<ExtensionFolder> {
    if matches!(find(dir), Found::Other) {
        return Err(CommandError::new(
            codes::CONFLICT,
            format!("{} has other things in it. Move it, then try again.", dir.display()),
        ));
    }
    write(dir)?;
    Ok(describe(dir))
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

    /// Give the folder a manifest that differs from ours as `change` says.
    fn change(dir: &Path, change: impl FnOnce(&mut Value)) {
        let mut there = manifest();
        change(&mut there);
        fs::write(dir.join(MANIFEST), there.to_string()).unwrap();
    }

    #[test]
    fn it_is_put_there_once_asked_for_and_not_before() {
        let (_home, dir) = home();
        assert_eq!(refresh(&dir).unwrap(), Vec::<String>::new());
        assert!(!dir.exists(), "a refresh does not make the folder");
        assert_eq!(describe(&dir).state, State::None);

        let put = install(&dir).unwrap();
        assert_eq!(put.state, State::Current);
        assert_eq!(put.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(put.version, Some(put.offered));
        for (name, bytes) in shipped() {
            assert_eq!(fs::read(dir.join(name)).unwrap(), *bytes, "{name}");
        }
        assert!(!dir.join(STAGED).exists());
    }

    #[test]
    fn an_older_one_is_brought_up_to_date() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        change(&dir, |m| m["version"] = json!("0.9.9.7"));
        fs::write(dir.join("background.js"), "old").unwrap();
        fs::write(dir.join("gone.js"), "no longer shipped").unwrap();
        assert_eq!(describe(&dir).state, State::Older);

        assert_eq!(refresh(&dir).unwrap(), Vec::<String>::new());
        assert_eq!(describe(&dir).state, State::Current);
        assert!(dir.join("gone.js").exists(), "nothing is deleted");
    }

    #[test]
    fn one_that_was_cut_off_is_finished() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        // Our version by its number, and not by what is in it.
        fs::write(dir.join("lib.js"), "").unwrap();
        assert_eq!(describe(&dir).state, State::Older);
        refresh(&dir).unwrap();
        assert_eq!(describe(&dir).state, State::Current);
        // A manifest that is damaged, and one that never came.
        fs::write(dir.join(MANIFEST), "{ \"name\": \"Jat").unwrap();
        refresh(&dir).unwrap();
        assert_eq!(describe(&dir).state, State::Current);
        fs::remove_file(dir.join(MANIFEST)).unwrap();
        fs::create_dir(dir.join(STAGED)).unwrap();
        refresh(&dir).unwrap();
        assert_eq!(describe(&dir).state, State::Current);
    }

    #[test]
    fn a_newer_one_is_left_alone_until_the_button_is_pressed() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        // Ten is more than nine, which text would deny.
        change(&dir, |m| {
            let next = numbers(m).last().unwrap() + 100;
            m["version"] = json!(format!("1.0.0.{next}"));
            m["version_name"] = json!("later");
        });
        fs::write(dir.join("lib.js"), "later").unwrap();
        assert_eq!(describe(&dir).state, State::Newer);
        assert_eq!(describe(&dir).version.as_deref(), Some("later"));
        refresh(&dir).unwrap();
        assert_eq!(fs::read(dir.join("lib.js")).unwrap(), b"later");
        assert_eq!(install(&dir).unwrap().state, State::Current);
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
            assert_eq!(describe(&dir).state, State::Taken, "{text}");
            refresh(&dir).unwrap();
            assert_eq!(install(&dir).unwrap_err().code, codes::CONFLICT);
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), text);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        // An empty one may be used, and a file is not a folder.
        let (_home, dir) = home();
        fs::create_dir(&dir).unwrap();
        assert_eq!(describe(&dir).state, State::None);
        fs::remove_dir(&dir).unwrap();
        fs::write(&dir, "a file").unwrap();
        assert_eq!(describe(&dir).state, State::Taken);
    }

    #[test]
    fn a_version_that_cannot_be_written_leaves_the_old_one_whole() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        change(&dir, |m| m["version"] = json!("0.9"));
        fs::write(dir.join("actlib.js"), "old").unwrap();
        // A file where the new version is to be written.
        fs::write(dir.join(STAGED), "in the way").unwrap();
        refresh(&dir).unwrap_err();
        assert_eq!(fs::read_to_string(dir.join("actlib.js")).unwrap(), "old");
        assert_eq!(describe(&dir).state, State::Older);
    }

    #[test]
    fn new_permissions_are_named() {
        let (_home, dir) = home();
        install(&dir).unwrap();
        change(&dir, |m| {
            m["version"] = json!("0.9");
            m["permissions"] = json!(["tabs", "idle", "storage", "alarms", "debugger"]);
            m["host_permissions"] = json!(["http://127.0.0.1/*"]);
        });
        let added = refresh(&dir).unwrap();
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
        let chrome = out.path().join("chrome");
        let mut there = Vec::new();
        names(&chrome, "", &mut there);
        there.sort();
        let shipped = shipped();
        let mut ours: Vec<_> = shipped.iter().map(|(name, _)| name.to_string()).collect();
        ours.sort();
        assert_eq!(ours, there);
        for (name, bytes) in &shipped {
            let packed = fs::read(chrome.join(name)).unwrap();
            if *name == MANIFEST {
                let packed: Value = serde_json::from_slice(&packed).unwrap();
                assert_eq!(manifest(), packed);
            } else {
                assert_eq!(packed, **bytes, "{name}");
            }
        }
    }
}
