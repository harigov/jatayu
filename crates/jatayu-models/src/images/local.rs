//! A quantized picture model, run by stable-diffusion.cpp's `sd-cli`.
//!
//! The weights are the ones the catalogue downloaded. The binary is the
//! pinned release, unpacked beside that download, unless `JATAYU_SD_CLI`
//! names one already on the machine.

use crate::error::{CommandError, CommandResult, codes};
use crate::local::files::{self, ImageWeightPaths};
use jatayu_core::imagegen::LocalImageModel;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A quantized model on a CPU can take several minutes for one picture.
const TIMEOUT: Duration = Duration::from_secs(10 * 60);

const ENV_BIN: &str = "JATAYU_SD_CLI";

// `BIN`, what the engine's program is called, and `limit_environment`, which
// keeps from it what a server holding several people was given to run.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

use platform::BIN;

/// What an unpacked engine's directory is called, before the checksum of the
/// archive it came from.
const ENGINE_DIR: &str = "engine-";

/// How much of what `sd-cli` prints is kept: its last words, which are where
/// a failure is explained.
const STDERR_KEPT: usize = 64 * 1024;

/// Make the scratch directory readable by this user alone. The picture is
/// written inside it, and the temp directory is shared with every other user
/// of the computer, so the default permissions would let one of them read it.
///
/// Created fresh, never adopted: a directory that already exists under this
/// name -- which another user could have made, with any mode -- is an error
/// rather than a place to write. The name is unique to this run.
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    jatayu_os::file::owner_only_dirs(&mut std::fs::DirBuilder::new()).create(path)
}

/// Run `bin` on `weights` and return the PNG it wrote, `size` pixels wide and
/// tall, with its scratch directory made inside `scratch_base`: see
/// [`super::paint`]. Killed once `stop` is set.
pub fn paint_in(
    bin: &Path,
    model: LocalImageModel,
    weights: &ImageWeightPaths,
    prompt: &str,
    (width, height): (u32, u32),
    scratch_base: Option<&Path>,
    stop: &AtomicBool,
) -> CommandResult<Vec<u8>> {
    // A model on this device: not on a phone.
    crate::capabilities::refuse_unless(
        crate::capabilities::capabilities().local_models,
        "A model on this device",
    )?;
    let base = scratch_base.map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
    let scratch = base.join(format!("jatayu-image-{}", unique()));
    create_private_dir(&scratch).map_err(|e| {
        CommandError::new(codes::IO, format!("could not start the image model: {e}"))
    })?;
    let _guard = Scratch(scratch.clone());
    let out = scratch.join("out.png");

    let mut cmd = Command::new(bin);
    // Both published recipes -- Klein's model card, and the stable-diffusion.cpp
    // guide to Z-Image on a 4 GB card -- turn on flash attention beside the
    // offload, which is what keeps the peak down on a small machine.
    cmd.arg("--diffusion-model")
        .arg(&weights.diffusion)
        .arg("--vae")
        .arg(&weights.vae)
        .arg("--llm")
        .arg(&weights.text_encoder)
        .arg("--cfg-scale")
        .arg("1.0")
        .arg("--steps")
        .arg(model.steps().to_string())
        .arg("--offload-to-cpu")
        .arg("--diffusion-fa")
        .arg("--vae-tiling")
        .arg("-W")
        .arg(width.to_string())
        .arg("-H")
        .arg(height.to_string());
    // On the command line: the pinned engine (master-1043) is not known to
    // read a prompt from a file, and a flag guessed at would fail every
    // picture. So the prompt is visible in the process list to other local
    // accounts, which a household server does not have; the environment,
    // which holds the server's keys, is not passed (below).
    cmd.arg("-p").arg(prompt);
    // On a server holding several people: only what a picture model needs to
    // run and find its GPU. `JATAYU_*` and the keys a deployment hands the
    // server are not the engine's. A personal installation passes its
    // environment on as it always did -- a person choosing a GPU with
    // `DRI_PRIME` or the PRIME offload variables expects the engine to see
    // them, and the keys in it are their own.
    platform::limit_environment(&mut cmd);
    cmd.arg("-o").arg(&out).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    // No console window over the application for the minutes a picture
    // takes, nor one that ends the run when somebody closes it.
    jatayu_os::process::without_console(&mut cmd);
    let mut child = spawn(&mut cmd).map_err(|e| {
        CommandError::new(
            codes::INVALID,
            format!("could not start the image engine ({}): {e}", bin.display()),
        )
    })?;
    let stderr = drain_tail(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CommandError::new(
                    codes::TIMED_OUT,
                    format!("{} did not finish within ten minutes", model.name()),
                ));
            }
            Ok(None) if stop.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CommandError::new(
                    codes::CANCELLED,
                    "nobody wants the picture any more",
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => {
                let _ = child.kill();
                return Err(CommandError::new(
                    codes::IO,
                    format!("the image engine stopped unexpectedly: {e}"),
                ));
            }
        }
    };

    if !status.success() {
        // Something the engine started could hold the pipe open after it has
        // gone; wait a little for what it wrote, not for that.
        let err = stderr.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        let err = String::from_utf8_lossy(&err);
        if let Some(why) = too_old(&err) {
            return Err(CommandError::new(codes::UNSUPPORTED, why));
        }
        let tail = tail(&err);
        return Err(CommandError::new(
            codes::INVALID,
            if tail.is_empty() {
                format!("{} failed ({status})", model.name())
            } else {
                format!("{} failed: {tail}", model.name())
            },
        ));
    }

    let png = std::fs::read(&out).map_err(|e| {
        CommandError::new(
            codes::UNREADABLE,
            format!("{} did not write a picture: {e}", model.name()),
        )
    })?;
    if png.is_empty() || !png.starts_with(b"\x89PNG") {
        return Err(CommandError::new(
            codes::UNREADABLE,
            format!("{} did not write a picture", model.name()),
        ));
    }
    Ok(png)
}

/// Start `cmd`, waiting out "text file busy".
///
/// Linux will not run a file that is open for writing anywhere, and a file
/// this process wrote a moment ago -- the engine, just unpacked -- can still
/// be open in a child another thread forked meanwhile, until that child's own
/// exec closes it. A few milliseconds, so a few short waits.
fn spawn(cmd: &mut Command) -> std::io::Result<Child> {
    let mut busy = 0;
    loop {
        match cmd.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && busy < 20 => {
                busy += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            outcome => return outcome,
        }
    }
}

/// Read a pipe to its end on a thread of its own, keeping the last
/// [`STDERR_KEPT`] bytes.
///
/// Not `backup::creds`'s `drain`, which keeps the first megabyte and stops
/// reading there: `sd-cli` logs every step, a child whose pipe is closed can
/// die of it mid-picture, and what is wanted is the end, where a failure is
/// explained. Read the whole time, so a child that fills the pipe never
/// stalls waiting for somebody to empty it.
fn drain_tail(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 8 * 1024];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        kept.extend_from_slice(&chunk[..n]);
                        if kept.len() > 2 * STDERR_KEPT {
                            kept.drain(..kept.len() - STDERR_KEPT);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            if kept.len() > STDERR_KEPT {
                kept.drain(..kept.len() - STDERR_KEPT);
            }
            let _ = sender.send(kept);
        });
    }
    receiver
}

/// What to say when the engine could not even be loaded, because this
/// system is older than the one it was built for -- see `sd_cli::SOURCES` in
/// the catalogue. The loader's own words name a symbol version and help
/// nobody.
fn too_old(stderr: &str) -> Option<String> {
    let glibc = stderr.contains("GLIBC") && stderr.contains("not found");
    let dyld = stderr.contains("dyld")
        && (stderr.contains("newer") || stderr.contains("Symbol not found"));
    if !glibc && !dyld {
        return None;
    }
    let needs = if dyld {
        "macOS 26 or later"
    } else {
        "Ubuntu 24.04 or later, or another Linux with glibc 2.38"
    };
    Some(format!(
        "The image engine does not run on this system: it needs {needs}. {ENV_BIN} can name an \
         sd-cli built on this computer instead."
    ))
}

/// Whether there is an engine to run, without unpacking it: one named by
/// `JATAYU_SD_CLI`, or the downloaded archive. What decides whether a
/// picture is offered at all; [`engine`] is what finds it to run.
pub fn engine_present() -> bool {
    std::env::var_os(ENV_BIN).is_some_and(|over| !over.is_empty())
        || files::sd_cli_archive().is_some()
}

/// The `sd-cli` to run: `JATAYU_SD_CLI` when it is set, otherwise the
/// one unpacked from the downloaded engine.
///
/// Reads and writes files, so it is called from a blocking thread.
pub fn engine() -> CommandResult<PathBuf> {
    if let Some(over) = std::env::var_os(ENV_BIN) {
        let path = PathBuf::from(over);
        if path.as_os_str().is_empty() {
            return Err(missing_engine());
        }
        return Ok(path);
    }
    let Some(archive) = files::sd_cli_archive() else {
        return Err(missing_engine());
    };
    unpacked(&archive.path, archive.sha256)
}

fn missing_engine() -> CommandError {
    CommandError::new(
        codes::INVALID,
        "The image engine has not been downloaded yet. Download it in Settings → Models.",
    )
}

/// The `sd-cli` in `archive`, unpacked beside it with everything else the
/// archive holds.
///
/// All of it, not `sd-cli` alone: it is linked against `libstable-diffusion`
/// and the ggml libraries packed with it, and looks for them beside itself
/// (`$ORIGIN`, `@executable_path`, a DLL's own directory). Into a directory
/// named for the archive's checksum, so that an engine a later build pins,
/// downloaded over this one, is unpacked afresh rather than the old binary
/// run on newer weights or flags. Used as it is only when every file the
/// archive lists is there at its size -- a Delete that stopped halfway, on a
/// library still in use on Windows, can leave the binary without what it
/// loads. And renamed into place whole, so that a directory is never seen
/// half-written.
///
/// Called under `images::PAINTING`, so nothing else in this process is
/// unpacking, or running from the directory being replaced.
fn unpacked(archive: &Path, sha256: &str) -> CommandResult<PathBuf> {
    let home = archive.parent().unwrap_or(Path::new("."));
    let dir = home.join(format!("{ENGINE_DIR}{}", &sha256[..sha256.len().min(16)]));
    let bin = dir.join(BIN);
    let file = std::fs::File::open(archive).map_err(|e| {
        CommandError::new(codes::IO, format!("could not open the image engine: {e}"))
    })?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| {
        CommandError::new(codes::UNREADABLE, "the image engine download is not a zip archive")
    })?;
    let members = members(&mut zip)?;
    if !members.iter().any(|m| m.name == BIN) {
        return Err(CommandError::new(
            codes::UNREADABLE,
            "the image engine download does not contain sd-cli",
        ));
    }
    if whole(&dir, &members) {
        return Ok(bin);
    }
    let staging = home.join(format!(".unpacking-{}", unique()));
    let outcome = unpack_into(&mut zip, &members, &staging).and_then(|()| {
        // Whatever an earlier, broken copy left behind.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&staging, &dir)
            .or_else(|e| if whole(&dir, &members) { Ok(()) } else { Err(unpack_failed(e)) })
    });
    let _ = std::fs::remove_dir_all(&staging);
    outcome?;
    forget_other_engines(home, &dir);
    Ok(bin)
}

/// One file the engine's archive holds, and what it unpacks to.
struct Member {
    index: usize,
    name: std::ffi::OsString,
    bytes: u64,
}

/// Every file in the archive that lands somewhere. An entry that names a
/// directory, or a link, is passed over: the archives pinned are flat, and
/// nothing in one decides where a file lands except its own name.
fn members(zip: &mut zip::ZipArchive<std::fs::File>) -> CommandResult<Vec<Member>> {
    let mut members = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|_| unreadable())?;
        if !entry.is_file() {
            continue;
        }
        let Some(path) = entry.enclosed_name() else { continue };
        let mut parts = path.components();
        if let (Some(Component::Normal(name)), None) = (parts.next(), parts.next()) {
            members.push(Member { index, name: name.to_os_string(), bytes: entry.size() });
        }
    }
    Ok(members)
}

/// Whether `dir` holds every member, each at its size.
fn whole(dir: &Path, members: &[Member]) -> bool {
    members.iter().all(|m| {
        std::fs::metadata(dir.join(&m.name)).is_ok_and(|f| f.is_file() && f.len() == m.bytes)
    })
}

fn unpack_into(
    zip: &mut zip::ZipArchive<std::fs::File>,
    members: &[Member],
    dest: &Path,
) -> CommandResult<()> {
    std::fs::create_dir_all(dest).map_err(unpack_failed)?;
    for member in members {
        let mut entry = zip.by_index(member.index).map_err(|_| unreadable())?;
        let target = dest.join(&member.name);
        let mut out = std::fs::File::create(&target).map_err(unpack_failed)?;
        std::io::copy(&mut entry, &mut out).map_err(unpack_failed)?;
        drop(out);
        jatayu_os::file::make_executable(&target).map_err(unpack_failed)?;
    }
    Ok(())
}

fn unreadable() -> CommandError {
    CommandError::new(codes::UNREADABLE, "the image engine download could not be read")
}

/// Engines unpacked from an archive no longer downloaded. Best effort: one
/// that will not go now goes with the model's folder.
fn forget_other_engines(home: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(home) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = entry.file_name().to_str().is_some_and(|n| n.starts_with(ENGINE_DIR));
        if ours && path != keep && path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn unpack_failed(e: std::io::Error) -> CommandError {
    CommandError::new(codes::IO, format!("could not unpack the image engine: {e}"))
}

/// A name nothing else in this process, or any other, is using.
fn unique() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn tail(text: &str) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= 400 {
        return trimmed.to_string();
    }
    trimmed.chars().skip(count - 400).collect()
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join(name);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn the_whole_engine_is_unpacked_beside_its_binary_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let zip = archive(
            dir.path(),
            "sd-cli.zip",
            &[
                (BIN, b"binary"),
                ("libstable-diffusion.so", b"library"),
                ("ggml-cpu-haswell.dll", b"backend"),
                ("nested/elsewhere.so", b"not flat"),
            ],
        );
        let bin = unpacked(&zip, "0123456789abcdef0123").unwrap();
        let engine = bin.parent().unwrap();
        assert_eq!(engine, dir.path().join("engine-0123456789abcdef"));
        assert_eq!(std::fs::read(&bin).unwrap(), b"binary");
        assert_eq!(std::fs::read(engine.join("libstable-diffusion.so")).unwrap(), b"library");
        assert_eq!(std::fs::read(engine.join("ggml-cpu-haswell.dll")).unwrap(), b"backend");
        assert!(!engine.join("elsewhere.so").exists());
        assert!(!engine.join("nested").exists());

        // Found, not unpacked again.
        std::fs::write(&bin, b"BINARY").unwrap();
        assert_eq!(unpacked(&zip, "0123456789abcdef0123").unwrap(), bin);
        assert_eq!(std::fs::read(&bin).unwrap(), b"BINARY");

        // Unpacked again when part of it has gone.
        std::fs::remove_file(engine.join("libstable-diffusion.so")).unwrap();
        assert_eq!(unpacked(&zip, "0123456789abcdef0123").unwrap(), bin);
        assert_eq!(std::fs::read(engine.join("libstable-diffusion.so")).unwrap(), b"library");
        assert_eq!(std::fs::read(&bin).unwrap(), b"binary");

        // Nothing left half-done beside it.
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.starts_with(".unpacking")), "{names:?}");
    }

    #[test]
    fn a_newer_engine_is_unpacked_afresh_and_the_old_one_goes() {
        let dir = tempfile::tempdir().unwrap();
        let zip = archive(dir.path(), "sd-cli.zip", &[(BIN, b"old")]);
        let old = unpacked(&zip, "aaaaaaaaaaaaaaaa").unwrap();

        let zip = archive(dir.path(), "sd-cli.zip", &[(BIN, b"new")]);
        let new = unpacked(&zip, "bbbbbbbbbbbbbbbb").unwrap();
        assert_ne!(old, new);
        assert_eq!(std::fs::read(&new).unwrap(), b"new");
        assert!(!old.exists(), "the old engine is still there");
    }

    #[test]
    fn an_archive_without_the_binary_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let zip = archive(dir.path(), "sd-cli.zip", &[("README.txt", b"no binary")]);
        let err = unpacked(&zip, "cccccccccccccccc").unwrap_err();
        assert_eq!(err.code, codes::UNREADABLE);
    }

    #[test]
    fn only_a_loader_that_could_not_start_the_engine_is_called_too_old() {
        assert!(too_old("version `GLIBCXX_3.4.32' not found (required by sd-cli)").is_some());
        assert!(
            too_old("dyld[1]: sd-cli built for macOS 26.0 which is newer than running OS")
                .unwrap()
                .contains("macOS 26")
        );
        assert!(too_old("error: model file not found").is_none());
        assert!(too_old("").is_none());
    }
}
