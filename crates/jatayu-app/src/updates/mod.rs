//! New versions of the app: finding out there is one, and becoming it.
//!
//! A check is one request for the newest release's `latest.json`, on GitHub,
//! a minute after the app starts and once a day after that. It says nothing
//! about this copy beyond what any request does (an address, and the
//! User-Agent every request of the app's carries). It can be turned off in
//! Settings → General, and a build with no key to check releases with
//! ([`manifest`]) never makes one.
//!
//! A version is mentioned once, as any other notice is ([`tell`]), and is
//! then the button in the top bar and what Settings says.
//!
//! Nothing is downloaded or installed until the person says so. Then, in
//! order: the installer is downloaded and checked; the vault is backed up, if
//! backups are set up, since a newer version may change the vault so that
//! this one cannot open it again; the new version is put in place
//! ([`install`]); and the app quits the way the tray's Quit does -- saving
//! what was being typed and locking the vault -- and starts again. Windows
//! cannot replace a running program, so there the last two are the other way
//! round, which is why [`closed`] is called as the process ends.
//!
//! This is written here rather than taken from `tauri-plugin-updater`: the
//! newest one this Tauri can use (2.12) deletes the Mac app when an install
//! fails, points every TLS client in the process at Debian's certificates,
//! and leaves a `.deb` half installed when it needs something new. The
//! signature, and the key it is checked with, are the same as the plugin's.
//!
//! A phone is updated by its store, and a server by whoever runs it.

mod install;
mod manifest;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use jatayu_core::Vault;
use jatayu_service::backup;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::events::{EventSink, Level, Notification};
use jatayu_service::http;
use jatayu_service::service::Service;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

use crate::audio::floor::Use;
use crate::machine_config;
use crate::state::AppState;
use install::Finish;
pub(crate) use install::program_to_start;
use manifest::{File, Kind, Offer, Platform};

/// Where the newest release describes itself. A redirect on GitHub's side to
/// whichever release is marked latest; drafts and pre-releases never are.
const LATEST: &str = "https://github.com/harigov/jatayu/releases/latest/download/latest.json";

/// Told to every window when [`update_status`] would answer differently.
const CHANGED: &str = "jatayu://update";

/// The notice's identity: a newer version's replaces an older one's. Also how
/// `jatayu_core::notice` knows where it came from and where a click on it
/// goes, and how the interface knows to put a
/// button on it (`App.svelte`).
pub const NOTICE_KEY: &str = "app-version";

const SETTINGS: &str = "updates.json";
const SEEN: &str = "updates-seen.json";

/// A start is busy enough without this.
const FIRST_CHECK: Duration = Duration::from_secs(60);
/// How often it is asked whether a check is due: a laptop that slept through
/// the hour it was due at makes it soon after waking.
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);
const CHECK_EVERY: SignedDuration = SignedDuration::from_hours(24);

/// More than any manifest, and far less than would matter.
const MANIFEST_MAX: usize = 256 * 1024;
/// How long a download may go without a byte arriving.
const STALLED: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    /// Whether to look for new versions without being asked.
    check: bool,
    /// The version the person said they did not want.
    skipped: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { check: true, skipped: None }
    }
}

/// The last answer, kept between runs: so that starting the app again is not
/// another question, and does not forget a version already found.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Seen {
    at: Option<Timestamp>,
    /// As it was served, signature and all: read with the same suspicion
    /// from here as from there.
    manifest: String,
    /// The version there has been a notice about, so that there is one and
    /// not one a day.
    told: Option<String>,
}

/// Everything known about updates, kept for the life of the process.
#[derive(Default)]
pub struct Updates(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    checked_at: Option<Timestamp>,
    /// Why the last check the person asked for, or the last install, failed.
    error: Option<String>,
    offer: Option<Offer>,
    progress: Option<Progress>,
    /// What to do once the app has closed.
    finish: Option<Finish>,
}

impl Updates {
    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// How far an update has got.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    step: Step,
    /// Bytes, while downloading.
    done: u64,
    total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Step {
    Downloading,
    BackingUp,
    Installing,
    /// Installed, and waiting for a meeting or a conversation to end.
    Waiting,
    Restarting,
}

/// Whether the vault can be copied before it is opened by a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum BackupPlan {
    /// It will be.
    Made,
    /// Nobody has said where backups go.
    NotSetUp,
    /// The vault is locked, so its backup settings cannot be read.
    Locked,
    /// There is no vault on this computer to copy: it is on a server, or
    /// another computer's, whose version is not this one's to change.
    NotHere,
}

/// What Settings and the top bar show. Mirrors the TS `UpdateStatus`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// Whether this build can look for new versions at all.
    supported: bool,
    current: String,
    check: bool,
    /// The version that is not wanted, on offer now or not.
    skipped: Option<String>,
    checked_at: Option<Timestamp>,
    error: Option<String>,
    available: Option<Available>,
    progress: Option<Progress>,
    backup: BackupPlan,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Available {
    version: String,
    published: Option<Timestamp>,
    page: String,
    /// Whether this copy can replace itself. If not, the page has a download.
    installs: bool,
    /// Whether the system will ask for the administrator's password.
    asks_password: bool,
    /// Of the download, in bytes.
    size: Option<u64>,
    skipped: bool,
}

fn updates(app: &AppHandle) -> tauri::State<'_, Updates> {
    app.state::<Updates>()
}

fn changed(app: &AppHandle) {
    let _ = app.emit(CHANGED, ());
}

/// The keys and address releases are read with. A test build may be pointed
/// at a server of its own; a shipped one cannot be.
fn source() -> (Vec<minisign_verify::PublicKey>, String) {
    if cfg!(any(debug_assertions, feature = "drive"))
        && let (Ok(url), Ok(key)) =
            (std::env::var("JATAYU_UPDATE_URL"), std::env::var("JATAYU_UPDATE_KEY"))
    {
        return (manifest::parse_key(&key).into_iter().collect(), url);
    }
    (manifest::public_keys(), LATEST.to_string())
}

fn platform() -> Platform {
    use tauri::utils::config::BundleType;
    let kind = match tauri::utils::platform::bundle_type() {
        // Says so on every Mac, an app or not; `install::place` finds out.
        Some(BundleType::App | BundleType::Dmg) => Some(Kind::App),
        Some(BundleType::Deb) => Some(Kind::Deb),
        Some(BundleType::Rpm) => Some(Kind::Rpm),
        Some(BundleType::AppImage) => Some(Kind::AppImage),
        Some(BundleType::Msi) => Some(Kind::Msi),
        Some(BundleType::Nsis) => Some(Kind::Nsis),
        None => None,
    };
    Platform { os: std::env::consts::OS, arch: std::env::consts::ARCH, kind }
}

fn client() -> CommandResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(20))
                // Between bytes, not for the whole of a download.
                .read_timeout(STALLED)
                .https_only(!cfg!(any(debug_assertions, feature = "drive")))
                .user_agent(http::USER_AGENT)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| CommandError::new(codes::NETWORK, format!("couldn’t start the fetcher: {e}")))
}

/// Look for a new version once a day, for as long as the process lives.
pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Whatever an earlier update left behind.
        let _ = std::fs::remove_dir_all(folder(&app));
        let keys = source().0;
        if keys.is_empty() {
            return;
        }
        let seen: Seen = machine_config::load(SEEN);
        if let Ok(newest) = manifest::read(seen.manifest.as_bytes(), &keys) {
            let offer = manifest::offer(&newest, &app.package_info().version, &platform());
            updates(&app).with(|u| {
                u.checked_at = seen.at;
                u.offer = offer;
            });
            changed(&app);
        }
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            let last = updates(&app).with(|u| u.checked_at);
            if machine_config::load::<Settings>(SETTINGS).check && is_due(last, Timestamp::now()) {
                // Not a failure to mention: nobody asked, and the next look
                // is an hour away.
                if let Err(e) = look(&app).await {
                    tracing::info!(error = %e.message, "could not look for a new version");
                }
            }
            tell(&app);
            tokio::time::sleep(LOOK_EVERY).await;
        }
    });
}

/// Say there is a new version, if there is one nobody has been told of. The
/// way every other notice goes: to the notices router, which writes it down
/// and hands it to the window, which shows it there or on the desktop.
fn tell(app: &AppHandle) {
    let offered = updates(app)
        .with(|u| u.offer.as_ref().filter(|_| u.progress.is_none()).map(|o| o.version.to_string()));
    let Some(version) = offered else { return };
    let settings: Settings = machine_config::load(SETTINGS);
    let seen: Seen = machine_config::load(SEEN);
    if !is_news(&version, &settings, &seen) {
        return;
    }
    let Some(sink) = notices(app) else { return };
    sink.notify(notice(&version, &app.package_info().version.to_string()));
    note_told(&version);
}

/// Where a notice about this computer goes. A vault on another computer keeps
/// its own notices, and this one goes no further than its window.
pub fn notices(app: &AppHandle) -> Option<Arc<dyn EventSink>> {
    let state = app.state::<AppState>();
    match state.local_service() {
        Some(service) => Some(service.events()),
        None => state.sink(),
    }
}

/// Whether a notice about `version` would say something new and welcome.
fn is_news(version: &str, settings: &Settings, seen: &Seen) -> bool {
    settings.check
        && settings.skipped.as_deref() != Some(version)
        && seen.told.as_deref() != Some(version)
}

/// Worded to be read on a phone as well, which can be sent it.
fn notice(version: &str, current: &str) -> Notification {
    Notification::new(Level::Info, format!("Jatayu {version} is out"))
        .body(format!(
            "Your computer has {current}. Update it there, in Settings \u{2192} General."
        ))
        .for_user()
        .key(NOTICE_KEY)
}

/// Remember that the person knows of `version`.
fn note_told(version: &str) {
    let seen = Seen { told: Some(version.to_string()), ..machine_config::load(SEEN) };
    if let Err(e) = machine_config::save(SEEN, &seen) {
        tracing::warn!(error = %e, "could not keep that a new version was mentioned");
    }
}

fn is_due(last: Option<Timestamp>, now: Timestamp) -> bool {
    // One made in the future was made before the clock was put right.
    last.is_none_or(|last| last > now || now.duration_since(last) >= CHECK_EVERY)
}

/// Ask for the newest release and keep what it offers.
async fn look(app: &AppHandle) -> CommandResult<()> {
    let (keys, url) = source();
    if keys.is_empty() {
        return Err(CommandError::new(
            codes::UNSUPPORTED,
            "This build doesn’t look for new versions.",
        ));
    }
    let response = client()?
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| http::transport(&e))?;
    if !response.status().is_success() {
        return Err(http::status_error("github.com", response.status(), "the list of releases"));
    }
    let body = http::read_capped(response, MANIFEST_MAX, || {
        "the release’s description is too long".into()
    })
    .await?;
    let newest = manifest::read(&body, &keys).map_err(|why| {
        CommandError::new(codes::INVALID, format!("The newest release wasn’t believed: {why}."))
    })?;
    let offer = manifest::offer(&newest, &app.package_info().version, &platform());
    let at = Some(Timestamp::now());
    let seen = Seen {
        at,
        manifest: String::from_utf8_lossy(&body).into_owned(),
        told: machine_config::load::<Seen>(SEEN).told,
    };
    if let Err(e) = machine_config::save(SEEN, &seen) {
        tracing::warn!(error = %e, "could not keep what is known of the newest version");
    }
    updates(app).with(|u| {
        u.checked_at = at;
        u.error = None;
        // Not from under an update that is being installed.
        if u.progress.is_none() {
            u.offer = offer;
        }
    });
    changed(app);
    Ok(())
}

async fn status(app: &AppHandle) -> UpdateStatus {
    let backup = backup_plan(app).await;
    let settings: Settings = machine_config::load(SETTINGS);
    updates(app).with(|u| UpdateStatus {
        supported: !source().0.is_empty(),
        current: app.package_info().version.to_string(),
        check: settings.check,
        skipped: settings.skipped.clone(),
        checked_at: u.checked_at,
        error: u.error.clone(),
        available: u.offer.as_ref().map(|offer| Available {
            version: offer.version.to_string(),
            published: offer.published,
            page: offer.page.clone(),
            installs: offer.file.is_some(),
            asks_password: matches!(offer.file, Some((Kind::Deb | Kind::Rpm, _))),
            size: offer.file.as_ref().map(|(_, file)| file.size),
            skipped: settings.skipped.as_deref() == Some(&*offer.version.to_string()),
        }),
        progress: u.progress,
        backup,
    })
}

/// The vault in this process, with the service it belongs to.
fn local_vault(app: &AppHandle) -> Option<(Arc<Service>, Arc<Vault>)> {
    let service = app.state::<AppState>().local_service()?;
    let vault = service.get()?;
    Some((service, vault))
}

async fn backup_plan(app: &AppHandle) -> BackupPlan {
    let Some((service, vault)) = local_vault(app) else { return BackupPlan::NotHere };
    if !vault.is_unlocked() {
        return BackupPlan::Locked;
    }
    let slot = service.backup_slot();
    tauri::async_runtime::spawn_blocking(move || {
        if !vault.supports_backup() {
            return BackupPlan::NotHere;
        }
        match slot.settings(&vault) {
            Ok(settings) if settings.destination.is_none() => BackupPlan::NotSetUp,
            // Settings that could not be read included: it is tried, fails
            // for the same reason, and that is put to the person. Going
            // ahead without a word is only for somebody told beforehand.
            _ => BackupPlan::Made,
        }
    })
    .await
    .unwrap_or(BackupPlan::Made)
}

/// Make a backup now and wait for it.
async fn back_up(app: &AppHandle) -> Result<(), String> {
    let Some((service, vault)) = local_vault(app) else { return Ok(()) };
    let slot = service.backup_slot();
    let wait = async || {
        while slot.running() {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    };
    // One already under way began before now, so it may have missed
    // something: this one is made after it.
    wait().await;
    let began = Timestamp::now();
    backup::task::start(&service, &vault, backup::Trigger::Now)?;
    wait().await;
    // How it went is written down just after the slot is let go.
    for _ in 0..40 {
        let vault = vault.clone();
        let status = tauri::async_runtime::spawn_blocking(move || vault.backup_status())
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if status.last_success.is_some_and(|at| at >= began) {
            return Ok(());
        }
        if status.last_attempt.is_some_and(|at| at >= began) {
            return Err(status.last_error.unwrap_or_else(|| "it was stopped".into()));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err("it didn’t finish".into())
}

/// What closing the app now would cut off, in words.
fn in_the_way(app: &AppHandle) -> Option<&'static str> {
    app.state::<AppState>().floor().holders().find_map(|held| match held {
        Use::Meeting => Some("A meeting is being recorded. Stop the recording, then update."),
        Use::Conversation => Some("You’re talking to Jatayu. End the chat, then update."),
        // Closing does not wait for these.
        Use::Dictation | Use::Listening => None,
    })
}

/// Where an installer is kept between its download and its use.
fn folder(app: &AppHandle) -> PathBuf {
    app.path().cache_dir().unwrap_or_else(|_| std::env::temp_dir()).join("jatayu").join("updates")
}

fn hex(sum: Sha256) -> String {
    sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Whether `path` is already, to the byte, what `file` describes.
async fn holds(path: &Path, file: &File) -> bool {
    let (path, size, sha256) = (path.to_path_buf(), file.size, file.sha256.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(mut there) = std::fs::File::open(&path) else { return false };
        if !there.metadata().is_ok_and(|m| m.len() == size) {
            return false;
        }
        let mut sum = Sha256::new();
        std::io::copy(&mut there, &mut sum).is_ok() && hex(sum) == sha256
    })
    .await
    .unwrap_or(false)
}

/// Download `file` into `folder` and check it is what was signed for.
async fn fetch(
    file: &File,
    folder: &Path,
    mut on_progress: impl FnMut(u64),
) -> CommandResult<PathBuf> {
    let failed = |e: std::io::Error| {
        CommandError::new(codes::IO, format!("The new version couldn’t be saved: {e}"))
    };
    // Its own name, for the installers that go by the ending, and no more of
    // a path than that.
    let name = Path::new(&file.name).file_name().unwrap_or_else(|| "update".as_ref());
    let path = folder.join(name);
    jatayu_core::fsutil::create_private_dir(folder)
        .map_err(|e| CommandError::new(codes::IO, e.to_string()))?;

    // Already here, when the update stopped to ask about a backup.
    if holds(&path, file).await {
        return Ok(path);
    }

    let mut response = client()?.get(&file.url).send().await.map_err(|e| http::transport(&e))?;
    if !response.status().is_success() {
        return Err(http::status_error("github.com", response.status(), "the download"));
    }
    let mut out = tokio::fs::File::create(&path).await.map_err(failed)?;
    let (mut sum, mut done) = (Sha256::new(), 0u64);
    while let Some(chunk) = response.chunk().await.map_err(|e| http::transport(&e))? {
        done += chunk.len() as u64;
        // No more than was promised is ever written.
        if done > file.size {
            break;
        }
        sum.update(&chunk);
        out.write_all(&chunk).await.map_err(failed)?;
        on_progress(done);
    }
    out.sync_all().await.map_err(failed)?;
    drop(out);
    if done != file.size || hex(sum) != file.sha256 {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(CommandError::new(
            codes::INVALID,
            "The download wasn’t complete, or not what was released, so it was thrown away. \
             Try again.",
        ));
    }
    Ok(path)
}

fn step(app: &AppHandle, step: Step) {
    updates(app).with(|u| u.progress = Some(Progress { step, done: 0, total: 0 }));
    changed(app);
}

/// Everything from the download to the app closing.
async fn update(app: &AppHandle, skip_backup: bool) -> CommandResult<()> {
    let offer = updates(app).with(|u| u.offer.clone());
    let Some(Offer { version, file: Some((kind, file)), .. }) = offer else {
        return Err(CommandError::new(codes::NOT_FOUND, "There is no new version to install."));
    };
    // Found out before the download rather than after it.
    let place = install::place(kind, &app.env())
        .map_err(|why| CommandError::new(codes::UNSUPPORTED, why))?;
    tracing::info!(%version, ?kind, "updating");

    updates(app).with(|u| {
        u.progress = Some(Progress { step: Step::Downloading, done: 0, total: file.size });
    });
    changed(app);
    let mut told = Instant::now();
    let path = fetch(&file, &folder(app), |done| {
        updates(app).with(|u| {
            u.progress = Some(Progress { step: Step::Downloading, done, total: file.size });
        });
        if told.elapsed() >= Duration::from_millis(250) {
            told = Instant::now();
            changed(app);
        }
    })
    .await?;

    if !skip_backup {
        match backup_plan(app).await {
            BackupPlan::Made => {
                step(app, Step::BackingUp);
                back_up(app).await.map_err(|why| {
                    CommandError::new(
                        codes::CONFIRM_REQUIRED,
                        format!("The vault couldn’t be backed up first: {why}"),
                    )
                })?;
            }
            BackupPlan::Locked => {
                return Err(CommandError::new(
                    codes::CONFIRM_REQUIRED,
                    "The vault is locked, so it couldn’t be backed up first.",
                ));
            }
            // Said before the button was pressed.
            BackupPlan::NotSetUp | BackupPlan::NotHere => {}
        }
    }

    // Again: a download and a backup take long enough for a call to begin.
    if let Some(why) = in_the_way(app) {
        return Err(CommandError::new(codes::BUSY, why));
    }
    step(app, Step::Installing);
    let finish = tauri::async_runtime::spawn_blocking(move || install::now(kind, &path, &place))
        .await
        .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))?
        .map_err(|why| CommandError::new(codes::IO, why))?;
    // A password can take as long to type as a meeting takes to begin, and
    // one may start recording by itself. What to do on closing is said only
    // afterwards, so that quitting meanwhile is only quitting.
    if in_the_way(app).is_some() {
        step(app, Step::Waiting);
        while in_the_way(app).is_some() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    updates(app).with(|u| u.finish = Some(finish));
    step(app, Step::Restarting);
    // While the main window can still be asked whether it is showing.
    crate::launch::updating(app);
    crate::tray::quit(app);
    Ok(())
}

/// The process is ending: do what had to wait for that.
pub fn closed(app: &AppHandle) {
    if let Some(finish) = updates(app).with(|u| u.finish.take()) {
        install::finish(&finish);
    }
}

#[tauri::command]
pub async fn update_status(app: AppHandle) -> CommandResult<UpdateStatus> {
    Ok(status(&app).await)
}

/// Look for a new version because somebody asked to.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> CommandResult<UpdateStatus> {
    look(&app).await?;
    // They are looking at the answer, which needs no notice as well.
    if let Some(version) = updates(&app).with(|u| u.offer.as_ref().map(|o| o.version.to_string())) {
        note_told(&version);
    }
    Ok(status(&app).await)
}

/// Change whether it is looked for daily, and which version is not wanted.
#[tauri::command]
pub async fn set_update_settings(
    app: AppHandle,
    check: bool,
    skipped: Option<String>,
) -> CommandResult<UpdateStatus> {
    machine_config::save(SETTINGS, &Settings { check, skipped })
        .map_err(|e| CommandError::new(codes::IO, e))?;
    changed(&app);
    Ok(status(&app).await)
}

/// Become the version on offer. Answers only when that failed, or a moment
/// before the app closes; how far it has got is in [`update_status`].
///
/// `confirm_required` means the vault could not be backed up first, and
/// `skip_backup` is the person's answer to that.
#[tauri::command]
pub async fn update_install(app: AppHandle, skip_backup: bool) -> CommandResult<()> {
    if let Some(why) = in_the_way(&app) {
        return Err(CommandError::new(codes::BUSY, why));
    }
    let claimed = updates(&app).with(|u| {
        if u.progress.is_some() {
            return false;
        }
        u.error = None;
        u.progress = Some(Progress { step: Step::Downloading, done: 0, total: 0 });
        true
    });
    if !claimed {
        return Err(CommandError::new(codes::BUSY, "The update is already under way."));
    }
    let done = update(&app, skip_backup).await;
    if let Err(e) = &done {
        tracing::warn!(error = %e.message, "the update was not installed");
        updates(&app).with(|u| {
            u.progress = None;
            u.error = Some(e.message.clone());
        });
        // A question, not an end: the answer may be to go on with it.
        if e.code != codes::CONFIRM_REQUIRED {
            let _ = std::fs::remove_dir_all(folder(&app));
        }
        changed(&app);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn a_check_is_made_once_a_day() {
        let now: Timestamp = "2026-12-12T12:00:00Z".parse().unwrap();
        assert!(is_due(None, now));
        assert!(!is_due(Some("2026-12-11T12:00:01Z".parse().unwrap()), now));
        assert!(is_due(Some("2026-12-11T12:00:00Z".parse().unwrap()), now));
        assert!(is_due(Some("2027-01-01T00:00:00Z".parse().unwrap()), now));
    }

    #[test]
    fn checking_is_on_until_turned_off() {
        assert!(serde_json::from_str::<Settings>("{}").unwrap().check);
        assert!(!serde_json::from_str::<Settings>(r#"{"check":false}"#).unwrap().check);
    }

    #[test]
    fn a_version_is_mentioned_once_and_not_at_all_when_declined() {
        let on = Settings::default();
        let told = |v: &str| Seen { told: Some(v.into()), ..Seen::default() };
        assert!(is_news("1.1.0", &on, &Seen::default()));
        assert!(!is_news("1.1.0", &on, &told("1.1.0")));
        assert!(is_news("1.2.0", &on, &told("1.1.0")), "the next one is news again");
        let skipped = Settings { skipped: Some("1.1.0".into()), ..Settings::default() };
        assert!(!is_news("1.1.0", &skipped, &Seen::default()));
        assert!(is_news("1.2.0", &skipped, &Seen::default()));
        let off = Settings { check: false, ..Settings::default() };
        assert!(!is_news("1.1.0", &off, &Seen::default()));
        // As the version before this one wrote it.
        let old: Seen = serde_json::from_str(r#"{"at":null,"manifest":"x"}"#).unwrap();
        assert_eq!(old.told, None);
    }

    #[test]
    fn the_notice_reaches_the_person_and_comes_from_its_own_source() {
        let notice = notice("1.1.0", "1.0.0");
        assert!(matches!(notice.reach, jatayu_service::events::Reach::User));
        assert_eq!(notice.title, "Jatayu 1.1.0 is out");
        let source = jatayu_core::notice::source_for_key(notice.key.as_deref(), None);
        assert_eq!(source, "versions");
        assert!(jatayu_core::notice::source(source).is_some());
    }

    /// One answer to one request, on this machine.
    fn serve(body: &'static [u8]) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 2048]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        url
    }

    fn promised(body: &[u8], url: String) -> File {
        let sum = Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
        File { name: "../Jatayu.deb".into(), url, size: body.len() as u64, sha256: sum }
    }

    #[tokio::test]
    async fn a_download_is_kept_only_if_it_is_what_was_signed_for() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("updates");

        let mut seen = 0;
        let path = fetch(&promised(b"an installer", serve(b"an installer")), &folder, |n| seen = n)
            .await
            .unwrap();
        assert_eq!(path, folder.join("Jatayu.deb"), "the name cannot lead out of the folder");
        assert_eq!(std::fs::read(&path).unwrap(), b"an installer");
        assert_eq!(seen, 12);

        // Asked for again, it is not downloaded again.
        let nobody = "http://127.0.0.1:1/Jatayu.deb".to_string();
        assert!(fetch(&promised(b"an installer", nobody.clone()), &folder, |_| {}).await.is_ok());
        // Unless it is no longer the file that was signed for.
        std::fs::write(&path, b"an imposter!").unwrap();
        assert!(fetch(&promised(b"an installer", nobody), &folder, |_| {}).await.is_err());
        std::fs::remove_file(&path).unwrap();

        for served in [&b"an imposter!"[..], b"an inst", b"an installer and more"] {
            let file = promised(b"an installer", serve(served));
            assert!(fetch(&file, &folder, |_| {}).await.is_err());
            assert!(!path.exists(), "what was refused is not left behind");
        }
    }
}
