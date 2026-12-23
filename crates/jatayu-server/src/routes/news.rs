//! A rendered story and its pictures.

use super::*;

// ---- news: a rendered story, a picture ------------------------------------
//
// The twins of `jatayu-app/src/protocol.rs`'s `jatayu://news/…` routes,
// over HTTP, calling straight into `jatayu_service::news::view`. Like
// mail's they check their scope explicitly rather than relying on a command
// table, because they are not commands: a story's body is written by a
// stranger, and the pictures inside it are fetched on a client's behalf.

#[derive(Deserialize)]
pub(super) struct NewsPart {
    /// `?part=notes|transcript|summary`: which of the story's documents a
    /// pane's tab draws. Absent, or a word this does not know, is the whole
    /// body -- see [`jatayu_service::news::view::BodyPart`].
    part: Option<String>,
}

pub(super) async fn get_news_body(
    State((server, transport)): Ctxt,
    Path(story): Path<String>,
    headers: HeaderMap,
    Query(q): Query<NewsPart>,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    ctx.require(Scope::News)?;
    let story =
        StoryId::parse(&story).map_err(|_| CommandError::new("invalid", "not a story id"))?;
    let part = jatayu_service::news::view::BodyPart::parse(q.part.as_deref().unwrap_or(""));

    let vault = rt.service.require()?;
    // A newsletter's body is a message's, drawn by mail, and what is kept of it
    // in Files -- its summary -- is made from that message. A client that may
    // read the Feed is not for that reason one that may read mail.
    let newsletter = {
        let vault = vault.clone();
        jatayu_service::blocking(move || Ok(vault.story(story)?.mail_message)).await?
    };
    if newsletter.is_some() {
        ctx.require(Scope::Mail)?;
    }
    let doc = jatayu_service::blocking(move || {
        jatayu_service::news::view::body_document(&vault, story, part)
    })
    .await?;

    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        // Decided fresh every time, as mail's is: whether pictures are hidden
        // changes when a person switches them on.
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        // Read by the interface's `fetch()` of this address, never by anything
        // inside the sandboxed frame. See `protocol.rs`'s `respond_news_body`.
        .header("x-news-images-hidden", if doc.images_hidden { "1" } else { "0" });
    // A newsletter's pictures are its message's -- `mail/img/{message}/..`
    // addresses -- so a remote client that kept them while they were shown
    // learns which message's to forget now that they are not.
    if let Some(message) = newsletter.filter(|_| doc.images_hidden) {
        response = response.header("x-news-message", message.to_string());
    }
    response
        .body(axum::body::Body::from(doc.html))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

/// `/v1/news/img/{story}/{token}`: a picture from a story's body, from the
/// vault when it was fetched before and from the public internet when it was
/// not -- never from a private address.
pub(super) async fn get_news_image(
    State((server, transport)): Ctxt,
    Path((story, token)): Path<(String, String)>,
    headers: HeaderMap,
) -> Answer<Response> {
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    ctx.require(Scope::News)?;
    let story =
        StoryId::parse(&story).map_err(|_| CommandError::new("invalid", "not a story id"))?;

    let vault = rt.service.require()?;
    let client = jatayu_service::http::public_client()?;
    let served = rt.service.story_image(&vault, client, story, &token).await?;
    // Never cached, for the reason `get_mail_image` gives.
    mail_bytes_response(served, "no-store")
}
