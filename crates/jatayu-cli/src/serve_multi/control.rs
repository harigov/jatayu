//! The administrator's socket.

use super::*;
use jatayu_core::activity::SecurityEvent;

// ---- the administrator's socket -------------------------------------------

/// One request in, one answer out: a line of JSON each way, then the
/// connection closes. Names, states and dates; a passphrase on the way in
/// for `unlock`, never echoed or logged.
async fn dispatch(inner: &Arc<Inner>, op: Value) -> std::result::Result<Value, String> {
    match op.get("op").and_then(Value::as_str) {
        Some("unlock") => {
            let passphrase = op
                .get("passphrase")
                .and_then(Value::as_str)
                .ok_or("the request has no passphrase")?
                .to_string();
            inner.unlock_system(passphrase).await
        }
        Some(verb @ ("disable" | "remove")) => {
            // The directory and the device list first, so nothing signed in
            // as them is answered again; then their runtime is wound down.
            let handle = op.get("handle").and_then(Value::as_str).map(str::to_string);
            let person = handle.and_then(|h| inner.directory.by_handle(&h).ok().flatten());
            let answer = apply(&inner.directory, &inner.registry, &inner.layout, &op)?;
            if let Some(record) = person {
                inner.retire(&record.id).await;
                if verb == "remove" {
                    inner.forget_use(&record.id);
                }
            }
            Ok(answer)
        }
        Some("removeDevice") => {
            let handle = op.get("handle").and_then(Value::as_str);
            let person = handle.and_then(|h| inner.directory.by_handle(h).ok().flatten());
            let id = op.get("id").and_then(Value::as_str);
            let name = id.and_then(|id| inner.registry.device(id)).map(|d| d.name);
            let answer = apply(&inner.directory, &inner.registry, &inner.layout, &op)?;
            // In that person's own Activity: somebody else took it off.
            if let Some(record) = person
                && let Some(host) = inner.host.get().and_then(Weak::upgrade)
                && let Ok(rt) = host.runtime_for(&record.id).await
            {
                jatayu_service::activity::note_security_on(
                    &rt.service,
                    "The server’s command line",
                    SecurityEvent::DeviceRemoved,
                    &name.unwrap_or_default(),
                    true,
                );
            }
            Ok(answer)
        }
        Some("usage" | "limits") => {
            let ledger = inner.ledger.as_ref().ok_or(
                "use of the shared models is not being counted: the usage ledger could not be \
                 opened when the server started",
            )?;
            apply_ledger(ledger, &inner.directory, &op)
        }
        Some("wake_test") => inner.wake_test(text(&op, "handle")?).await,
        Some("backup_key_set") => inner.backup_key_set(text(&op, "code")?, text(&op, "tail")?),
        Some("backup_key_show") => {
            inner.backup_key_show(text(&op, "passphrase")?.to_string()).await
        }
        Some("backups_status") => inner.backups_status(),
        Some("backup_set") => {
            let choice = serde_json::from_value::<BackupChoice>(op.clone())
                .map_err(|_| "that was not a request")?;
            inner.backup_destination_set(choice)
        }
        Some("backups_run") => inner.backups_run(op.get("handle").and_then(Value::as_str)),
        Some("restore_begin") => inner.restore_begin(text(&op, "handle")?).await,
        Some("restore_end") => inner.restore_end(text(&op, "handle")?),
        // Only here, never in `apply`'s offline path: a pairing code lives in
        // the running server's memory, and one minted with no server running
        // would be a link to nothing.
        Some("pair") => inner.pairing_link(
            text(&op, "handle")?,
            op.get("desktop").and_then(Value::as_bool).unwrap_or(false),
            op.get("host").and_then(Value::as_str),
        ),
        _ => apply(&inner.directory, &inner.registry, &inner.layout, &op),
    }
}

/// Listen on `path`: owner-only, and each connection's peer is checked, so a
/// socket somebody made reachable by mistake still answers only the user the
/// server runs as and root.
pub(super) fn serve_control(
    inner: Arc<Inner>,
    path: PathBuf,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    // A socket left by a server that crashed would refuse to bind; a live
    // one would still be holding it, and `serve` is the only thing that
    // starts here.
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    // The owner of the file we just made is whoever this server runs as.
    let owner = std::fs::metadata(&path)?.uid();
    Ok(tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                // Out of descriptors, say: do not spin on it.
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let inner = inner.clone();
            tokio::spawn(async move {
                if let Err(e) = serve_one(inner, stream, owner).await {
                    warn_command_failed(&e);
                }
            });
        }
    }))
}

fn warn_command_failed(e: &std::io::Error) {
    // Content-free by construction: an I/O error names no request.
    eprintln!("warning: an administrator's command failed to complete ({e})");
}

async fn serve_one(
    inner: Arc<Inner>,
    stream: tokio::net::UnixStream,
    owner: u32,
) -> std::io::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    let uid = stream.peer_cred()?.uid();
    if uid != owner && uid != 0 {
        return Ok(());
    }
    let (read, mut write) = stream.into_split();
    // A request is a line; anything much longer is not one.
    let mut reader = tokio::io::BufReader::new(read.take(64 * 1024));
    let mut line = String::new();
    let got = tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut line)).await;
    let reply = match got {
        Ok(Ok(n)) if n > 0 => match serde_json::from_str::<Value>(line.trim()) {
            Ok(op) => match dispatch(&inner, op).await {
                Ok(data) => json!({ "ok": true, "data": data }),
                Err(error) => json!({ "ok": false, "error": error }),
            },
            Err(_) => json!({ "ok": false, "error": "that was not a request" }),
        },
        _ => json!({ "ok": false, "error": "no request arrived" }),
    };
    let mut out = reply.to_string();
    out.push('\n');
    write.write_all(out.as_bytes()).await?;
    write.shutdown().await
}
