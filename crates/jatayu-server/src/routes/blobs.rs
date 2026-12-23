//! Attachments, by the address of their bytes.

use super::*;

// ---- attachments ---------------------------------------------------------

pub(super) async fn put_blob(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Answer<Json<String>> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    let bytes = read_body(body, Service::MAX_ATTACHMENT_BYTES).await?;
    Ok(Json(rt.service.put_blob(&ctx, bytes).await?))
}

#[derive(Deserialize)]
pub(super) struct BlobQuery {
    /// `?w=`: the picture made this wide, for a slot narrower than it -- one
    /// of the widths on offer, or else the original (see
    /// `jatayu_service::Service::scaled_blob`).
    w: Option<String>,
}

/// Serve part of an attachment, honouring `Range`.
///
/// The same arithmetic the desktop's `jatayu://` handler uses, from the same
/// module, so a video seeks over a network exactly as it seeks off a disk: two
/// chunks decrypted rather than a whole file downloaded.
pub(super) async fn get_blob(
    State((server, transport)): Ctxt,
    Path(id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<BlobQuery>,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    // A write-only token -- a collector's heartbeats, a phone's health push
    // -- reads nothing, and the blob store holds every sealed file and what
    // a connector sent for a clinical document as well as pictures. It is
    // the token most likely to leak.
    refuse_write_only(&ctx)?;
    // A blob is addressed by its hash and carries no word of whose it is: a
    // sealed file of any part, a clinical document, an attachment. A scoped
    // device that learned an address would read it whatever it holds, so only
    // a whole client (which includes the media token a browser's pictures
    // are fetched with) may ask.
    ctx.require(Scope::All)?;
    let id = BlobId::parse(&id).map_err(|_| CommandError::new("invalid", "not a blob address"))?;

    // A smaller copy is answered whole, whatever range was asked for: it is
    // not the blob, and a range of the blob would not be a range of it.
    if let Some(width) = q.w.as_deref().and_then(jatayu_service::mail::view::width_tier) {
        let vault = rt.service.require()?;
        if let Some(bytes) = rt.service.scaled_blob(&vault, id, width).await {
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, jatayu_core::media::sniff_mime(&bytes))
                .header(header::CONTENT_LENGTH, bytes.len().to_string())
                // Named by the blob and the width, so as lasting as the blob's.
                .header(
                    header::CACHE_CONTROL,
                    vault_cache_control(transport, "private, max-age=31536000, immutable"),
                )
                .body(axum::body::Body::from(bytes.to_vec()))
                .map_err(|e| CommandError::new("internal", e.to_string()).into());
        }
    }

    let total = rt.service.blob_len(id)?;
    let plan =
        jatayu_core::media::plan(total, headers.get(header::RANGE).and_then(|v| v.to_str().ok()));
    let bytes = rt.service.blob_range(id, plan.start, plan.len)?;

    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, jatayu_core::media::sniff_mime(&bytes))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        // Blobs are content-addressed, so the bytes behind a URL can never
        // change and a client on this machine may cache them for ever -- but
        // see `vault_cache_control` for why one that is a browser may not.
        .header(
            header::CACHE_CONTROL,
            vault_cache_control(transport, "private, max-age=31536000, immutable"),
        );
    response = if plan.partial {
        response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, plan.content_range())
    } else {
        response.status(StatusCode::OK)
    };
    response
        .body(axum::body::Body::from(bytes))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}
