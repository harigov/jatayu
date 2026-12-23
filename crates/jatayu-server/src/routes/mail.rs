//! A rendered body, a part, a remote image.

use super::*;

// ---- mail: a rendered body, a part, a remote image -----------------------
//
// The same three things `jatayu-app/src/protocol.rs`'s `jatayu://mail/…`
// routes answer, over HTTP instead -- both transports call straight into
// `jatayu_service::mail::view`, which is where the actual logic (and its
// tests) live. See that module's docs for why none of this is a JSON
// command: a rendered body is bytes, not a result `Service::call` returns.
//
// Unlike `get_blob`, which is content-addressed and open to anything a
// paired device can reach, these three check `Scope::Mail` explicitly: a
// `MailMessageId` is not an opaque hash, and mail is the one domain whose
// contents are written by strangers -- see `ctx::Scope::Mail`'s own docs.

pub(super) async fn get_mail_body(
    State((server, transport)): Ctxt,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    ctx.require(Scope::Mail)?;
    let id =
        MailMessageId::parse(&id).map_err(|_| CommandError::new("invalid", "not a message id"))?;

    let vault = rt.service.require()?;
    let one_off = rt.service.remote_images_allowed_once(id);
    let allow_remote = jatayu_service::mail::view::remote_images_allowed(&vault, id, one_off)?;
    let doc = jatayu_service::mail::view::body_document(&vault, id, allow_remote)?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        // A rendered body is decided fresh every time -- whether images are
        // hidden can change between two requests for the same id -- so it
        // must never be believed from a cache. See `protocol.rs`'s own
        // `mail/body` route for the identical header.
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        // Read by the interface's `fetch()` of this address -- never by
        // anything inside the sandboxed frame itself -- to show "images
        // hidden" without parsing the document. See
        // `ui/src/lib/mailview.ts`.
        .header("x-mail-images-hidden", doc.images_hidden.to_string())
        .body(axum::body::Body::from(doc.html))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

pub(super) async fn get_mail_part(
    State((server, transport)): Ctxt,
    Path((message_id, identifier)): Path<(String, String)>,
    headers: HeaderMap,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    ctx.require(Scope::Mail)?;
    let message_id = MailMessageId::parse(&message_id)
        .map_err(|_| CommandError::new("invalid", "not a message id"))?;

    let vault = rt.service.require()?;
    let served = jatayu_service::mail::view::part(&vault, message_id, &identifier)?;
    mail_bytes_response(
        served,
        vault_cache_control(transport, "private, max-age=31536000, immutable"),
    )
}

/// `/v1/mail/img/{message_id}/{token}` -- the shape
/// `jatayu-mail::sanitize::sanitize` writes into a message's HTML today.
/// The message id comes first, matching `/v1/mail/part/{message_id}/{identifier}`'s
/// own order, so both routes share one shape.
pub(super) async fn get_mail_image(
    State((server, transport)): Ctxt,
    Path((message_id, token)): Path<(String, String)>,
    headers: HeaderMap,
) -> Answer<Response> {
    mail_image_response(&server, transport, &headers, &message_id, &token).await
}

#[derive(Deserialize)]
pub(super) struct MailImageQuery {
    /// The message this image belongs to -- `jatayu://mail/img/{token}?m={msg}`'s
    /// own query parameter, named to match.
    m: String,
}

/// `/v1/mail/img/{token}?m={message_id}` -- the image address's first
/// shape, with the message id in a query parameter rather than the path.
/// Still answered, and will be for as long as a vault might hold a body
/// sanitised before `sanitize::sanitize` started writing the message id
/// into the path: a stored body is sealed at sync time and never
/// re-sanitised to migrate it to the new shape, so a route that stopped
/// understanding the old one would break every remote image in a message
/// synced before this change. See `crates/jatayu-app/src/protocol.rs`'s
/// identical fallback for the desktop transport.
pub(super) async fn get_mail_image_legacy(
    State((server, transport)): Ctxt,
    Path(token): Path<String>,
    headers: HeaderMap,
    Query(q): Query<MailImageQuery>,
) -> Answer<Response> {
    mail_image_response(&server, transport, &headers, &q.m, &token).await
}

/// What both `get_mail_image` and `get_mail_image_legacy` do once they have
/// a message id and a token, whichever shape of address it arrived in.
async fn mail_image_response(
    server: &Arc<Server>,
    transport: Transport,
    headers: &HeaderMap,
    message_id: &str,
    token: &str,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(server, transport, headers).await?;
    ctx.require(Scope::Mail)?;
    let message_id = MailMessageId::parse(message_id)
        .map_err(|_| CommandError::new("invalid", "not a message id"))?;

    let vault = rt.service.require()?;
    let one_off = rt.service.remote_images_allowed_once(message_id);
    let client = jatayu_service::http::public_client()?;
    let served = rt.service.remote_image(&vault, client, message_id, token, one_off).await?;
    // Never cached: a placeholder answered before permission was granted
    // must not shadow the real picture once it is.
    mail_bytes_response(served, "no-store")
}

pub(super) fn mail_bytes_response(
    served: jatayu_service::mail::view::PartResponse,
    cache_control: &str,
) -> Answer<Response> {
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, served.content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header("x-content-type-options", "nosniff");
    if served.attachment {
        let filename = served.filename.as_deref().unwrap_or("attachment");
        response = response.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename.replace('"', "'")),
        );
    }
    response
        .body(axum::body::Body::from(served.bytes))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}
