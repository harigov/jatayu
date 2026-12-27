//! A blob, from the vault here or on another computer, whole, at a width or
//! in part.

use jatayu_service::error::{CommandError, CommandResult, codes};

use super::*;

/// The same response, from a vault this process does not hold.
pub(super) async fn serve_remote(
    remote: &std::sync::Arc<crate::remote::Remote>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let path = request.uri().path().trim_start_matches('/').to_string();
    if BlobId::parse(&path).is_err() {
        return error(StatusCode::BAD_REQUEST, "not a blob address");
    }
    // Made smaller on the machine holding the vault, so only the smaller copy
    // crosses the network. Anything else -- the original answered in parts,
    // an error -- is the ordinary path's to answer.
    if let Some(width) = asked_width(request)
        && let Ok(Some(bytes)) = remote.client.blob_scaled(&path, width).await
    {
        return respond_whole(bytes);
    }

    let total = match remote.client.blob_len(&path).await {
        Ok(n) => n,
        Err(e) => {
            tracing::debug!(id = %path, error = %e, "media request for an unknown blob");
            return error(StatusCode::NOT_FOUND, "no such attachment");
        }
    };
    // The same planner the local path uses, so a range means the same thing on
    // both -- including the cap that stops a webview asking for a whole film.
    let plan =
        media::plan(total, request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()));

    let bytes = match remote.client.blob_range(&path, plan.start, plan.len).await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(id = %path, error = %e, "could not read a remote attachment");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "couldn’t read the attachment");
        }
    };
    respond(plan, bytes)
}

pub(super) fn serve<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let Some(state) = app.try_state::<AppState>() else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "application state is missing");
    };
    // The vault in this process. A window looking at one on another computer
    // is served by `serve_remote`, never by this.
    let Some(service) = state.local_service() else {
        return error(StatusCode::NOT_FOUND, "no vault is open");
    };
    let Some(vault) = service.get() else {
        return error(StatusCode::NOT_FOUND, "no vault is open");
    };
    // A locked vault must not serve media. Without this the lock screen would
    // still leak every photo in the journal to anything that guessed a URL.
    if !vault.is_unlocked() {
        return error(StatusCode::FORBIDDEN, "vault is locked");
    }

    // jatayu://localhost/<64 hex characters>
    let Ok(id) = BlobId::parse(request.uri().path().trim_start_matches('/')) else {
        return error(StatusCode::BAD_REQUEST, "not a blob address");
    };

    let total = match service.blob_len(id) {
        Ok(n) => n,
        Err(e) => {
            tracing::debug!(%id, error = %e, "media request for an unknown blob");
            return error(StatusCode::NOT_FOUND, "no such attachment");
        }
    };

    let plan =
        media::plan(total, request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()));

    let bytes = match service.blob_range(id, plan.start, plan.len) {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(%id, error = %e, "could not read attachment");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "couldn’t read the attachment");
        }
    };

    respond(plan, bytes)
}

/// How much of a blob's start [`read_blob`] reads to know what it is.
#[cfg(desktop)]
const SNIFFED: u64 = 64;

/// Part of a blob, for the player's loopback server ([`crate::player`]), under
/// the rules of the two routes above. Unlike theirs, the type is what the
/// blob's *start* says, whichever part is asked for: that server asks for one
/// byte to learn the type and the length.
#[cfg(desktop)]
pub(crate) async fn read_blob(
    session: Option<SessionHandle>,
    id: BlobId,
    range: Option<String>,
) -> Result<FilePart, Refusal> {
    let refuse = |status, message| Box::new(error(status, message));
    let read = match session {
        Some(SessionHandle::Local(service)) => {
            let Some(vault) = service.get() else {
                return Err(refuse(StatusCode::NOT_FOUND, "no vault is open"));
            };
            if !vault.is_unlocked() {
                return Err(refuse(StatusCode::FORBIDDEN, "vault is locked"));
            }
            jatayu_service::blocking(move || {
                let plan = media::plan(service.blob_len(id)?, range.as_deref());
                let head = service.blob_range(id, 0, plan.total.min(SNIFFED))?;
                Ok((plan, head, service.blob_range(id, plan.start, plan.len)?))
            })
            .await
        }
        Some(SessionHandle::Remote(remote)) => {
            async {
                let hex = id.to_string();
                let plan = media::plan(remote.client.blob_len(&hex).await?, range.as_deref());
                let head = remote.client.blob_range(&hex, 0, plan.total.min(SNIFFED)).await?;
                let bytes = remote.client.blob_range(&hex, plan.start, plan.len).await?;
                Ok::<_, jatayu_service::error::CommandError>((plan, head, bytes))
            }
            .await
        }
        None => {
            return Err(refuse(StatusCode::INTERNAL_SERVER_ERROR, "application state is missing"));
        }
    };
    match read {
        Ok((plan, head, bytes)) => {
            Ok(FilePart { mime: media::sniff_mime(&head).to_string(), plan, bytes, current: false })
        }
        Err(e) => {
            tracing::debug!(%id, error = %e, "could not read an attachment for the player");
            Err(Box::new(error_from(&e)))
        }
    }
}

/// The whole of blob `id` written into `file`, a chunk at a time, from the
/// vault here or on another computer: a save of an attachment, which the
/// webview cannot download from this scheme itself.
pub(crate) async fn blob_to(
    session: SessionHandle,
    id: BlobId,
    file: &std::fs::File,
) -> CommandResult<()> {
    use std::io::Write;
    let failed = |e: std::io::Error| CommandError::new(codes::IO, e.to_string());
    let short = || CommandError::new(codes::IO, "that attachment stopped part way through");
    let mut file = file.try_clone().map_err(failed)?;
    let chunk = crate::handoff::CHUNK as u64;
    match session {
        SessionHandle::Local(service) => {
            service.require_unlocked()?;
            jatayu_service::blocking(move || {
                let total = service.blob_len(id)?;
                let mut at = 0;
                while at < total {
                    let bytes = service.blob_range(id, at, chunk.min(total - at))?;
                    if bytes.is_empty() {
                        return Err(short());
                    }
                    file.write_all(&bytes).map_err(failed)?;
                    at += bytes.len() as u64;
                }
                Ok(())
            })
            .await
        }
        SessionHandle::Remote(remote) => {
            let id = id.to_hex();
            let total = remote.client.blob_len(&id).await?;
            let mut at = 0;
            while at < total {
                let bytes = remote.client.blob_range(&id, at, chunk.min(total - at)).await?;
                if bytes.is_empty() {
                    return Err(short());
                }
                file.write_all(&bytes).map_err(failed)?;
                at += bytes.len() as u64;
            }
            Ok(())
        }
    }
}

/// The width a blob address asks for its picture at (`?w=`), when it is one
/// of those on offer; any other is the original.
pub(super) fn asked_width(request: &Request<Vec<u8>>) -> Option<u32> {
    let w = query_param(request.uri().query()?, "w")?;
    jatayu_service::mail::view::width_tier(&w)
}

/// A blob asked for at a width, made smaller in this vault: `None` for the
/// original, which [`serve`] answers.
pub(super) async fn serve_scaled(
    service: &std::sync::Arc<jatayu_service::Service>,
    request: &Request<Vec<u8>>,
) -> Option<Response<Vec<u8>>> {
    let width = asked_width(request)?;
    let id = BlobId::parse(request.uri().path().trim_start_matches('/')).ok()?;
    let vault = service.get()?;
    let bytes = service.scaled_blob(&vault, id, width).await?;
    Some(respond_whole(bytes.to_vec()))
}

/// A smaller copy, whole. Cached as the blob is: the address names the blob,
/// whose bytes never change, and the width, which decides the copy.
fn respond_whole(bytes: Vec<u8>) -> Response<Vec<u8>> {
    let len = bytes.len() as u64;
    respond(media::ResponsePlan { start: 0, len, total: len, partial: false }, bytes)
}

/// The response both paths build, so a local vault and a remote one answer a
/// range request identically.
pub(super) fn respond(plan: media::ResponsePlan, bytes: Vec<u8>) -> Response<Vec<u8>> {
    let mut builder = Response::builder()
        .header(header::CONTENT_TYPE, media::sniff_mime(&bytes))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        // Blobs are content-addressed, so the bytes behind a URL can never
        // change and the webview may cache them indefinitely.
        .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable");

    builder = if plan.partial {
        builder
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, plan.content_range())
    } else {
        builder.status(StatusCode::OK)
    };

    builder
        .body(bytes)
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "couldn’t build a response"))
}

#[cfg(test)]
mod blob_width_tests {
    use super::*;

    fn request(uri: &str) -> Request<Vec<u8>> {
        Request::builder().uri(uri).body(Vec::new()).expect("a test URI is always well formed")
    }

    /// What `mediaUrl(blob, w)` builds, in both shapes of the address; a width
    /// not on offer, or none, is the original.
    #[test]
    fn a_blob_address_asks_for_a_width_on_offer_or_for_the_original() {
        let blob = "ab".repeat(32);
        for (uri, want) in [
            (format!("jatayu://localhost/{blob}?w=96"), Some(96)),
            (format!("http://jatayu.localhost/{blob}?w=400"), Some(400)),
            (format!("jatayu://localhost/{blob}?w=800"), None),
            (format!("jatayu://localhost/{blob}?w="), None),
            (format!("jatayu://localhost/{blob}"), None),
        ] {
            assert_eq!(asked_width(&request(&uri)), want, "{uri}");
        }
        // The width rides the query, so the path is still the blob's address.
        let asked = request(&format!("jatayu://localhost/{blob}?w=200"));
        assert!(BlobId::parse(asked.uri().path().trim_start_matches('/')).is_ok());
    }

    #[test]
    fn a_smaller_copy_is_whole_and_kept_as_long_as_its_blob() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0].to_vec();
        let response = respond_whole(jpeg.clone());
        assert_eq!(response.status(), StatusCode::OK);
        let said = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
        assert_eq!(said(header::CONTENT_TYPE), Some("image/jpeg"));
        assert_eq!(said(header::CONTENT_LENGTH), Some("8"));
        assert_eq!(said(header::CACHE_CONTROL), Some("private, max-age=31536000, immutable"));
        assert!(response.headers().get(header::CONTENT_RANGE).is_none());
        assert_eq!(response.body(), &jpeg);
    }
}

#[cfg(all(test, desktop))]
mod read_blob_tests {
    use std::sync::Arc;

    use super::*;

    #[tokio::test]
    async fn the_player_reads_a_part_under_the_type_of_the_whole_and_nothing_once_locked() {
        let dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig {
                password: Some("correct horse battery staple".into()),
                kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
                ..Default::default()
            },
        )
        .unwrap();
        let service = Arc::new(jatayu_service::Service::new());
        service.set(vault);
        let mut sound = b"OggS".to_vec();
        sound.resize(500, 7);
        let ctx = jatayu_service::Ctx::local();
        let id = BlobId::parse(&service.put_blob(&ctx, sound).await.unwrap()).unwrap();
        let session = SessionHandle::Local(service.clone());

        let asked = Some("bytes=100-199".into());
        let Ok(part) = read_blob(Some(session.clone()), id, asked).await else {
            panic!("a part of the blob");
        };
        assert_eq!(part.mime, "audio/ogg");
        assert_eq!((part.plan.start, part.plan.total, part.bytes.len()), (100, 500, 100));

        service.get().unwrap().lock();
        let refused = read_blob(Some(session), id, None).await.err().expect("locked");
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    }
}
