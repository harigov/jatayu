//! A blob, from the vault here or on another computer, whole, at a width or
//! in part.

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
            return error(StatusCode::INTERNAL_SERVER_ERROR, "could not read the attachment");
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
            return error(StatusCode::INTERNAL_SERVER_ERROR, "could not read the attachment");
        }
    };

    respond(plan, bytes)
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
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not build a response"))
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
