//! The `mail/` addresses: a message's body, its parts and its pictures.

use super::*;

// ---- mail ------------------------------------------------------------------

/// Which of the three `mail/…` addresses a request named, with the ids
/// already parsed -- everything after this point works with real
/// [`MailMessageId`]s, never strings a route handler has to re-validate.
#[derive(Debug)]
pub(super) enum MailRoute {
    /// `mail/body/{id}`.
    Body(MailMessageId),
    /// `mail/part/{message}/{content_id_or_index}`.
    Part(MailMessageId, String),
    /// `mail/img/{message}/{token}`, or the older `mail/img/{token}?m={message}`
    /// -- see the module docs on why both still parse.
    Img(String, MailMessageId),
}

/// Parses `request`'s path (and, for the image route's older shape, its
/// query) into a [`MailRoute`], with every segment percent-decoded exactly
/// once -- see the module docs. A pure function of the request, deliberately
/// apart from anything that touches a vault, so a test can drive it with a
/// URL taken straight from [`jatayu_mail::sanitize::sanitize`]'s own
/// output rather than one this file's tests would otherwise have to
/// hand-assemble and hope stays in step with what the sanitiser writes.
/// The `body/…`, `part/…` or `img/…` remainder of a mail address, in
/// whichever of its two shapes this platform's webview produced -- or
/// `None` for a request that is not a mail address at all.
///
/// # Why there are two shapes
///
/// Everywhere a custom scheme is genuinely a scheme, `jatayu://mail/body/x`
/// arrives with `mail` as its host and `/body/x` as its path. On Windows and
/// Android there is no such scheme: Tauri maps the whole of `jatayu://`
/// onto an ordinary `http://jatayu.localhost` origin, so *every* address
/// this handler serves shares one host and `mail` has nowhere left to ride
/// but the first path segment -- `http://jatayu.localhost/mail/body/x`.
/// `ui/src/lib/mailview.ts` makes the same platform check when it builds
/// these addresses, and `ui/src/lib/api.ts`'s `mediaUrl` has always made it
/// for blobs.
///
/// A blob can never be mistaken for mail here: its path is a single
/// content-addressed hex id, which has no `mail/` prefix and no second
/// segment.
pub(super) fn mail_path(request: &Request<Vec<u8>>) -> Option<String> {
    let path = request.uri().path().trim_start_matches('/');
    if request.uri().host() == Some("mail") {
        return Some(path.to_string());
    }
    path.strip_prefix("mail/").map(str::to_string)
}

pub(super) fn parse_mail_route(request: &Request<Vec<u8>>) -> Option<MailRoute> {
    let path = mail_path(request)?;
    let mut segments = path.split('/');
    match (segments.next(), segments.next(), segments.next(), segments.next()) {
        (Some("body"), Some(id), None, None) => {
            MailMessageId::parse(&percent_decode(id)).ok().map(MailRoute::Body)
        }
        (Some("part"), Some(msg), Some(identifier), None) => {
            let msg = percent_decode(msg);
            let identifier = percent_decode(identifier);
            MailMessageId::parse(&msg).ok().map(|m| MailRoute::Part(m, identifier))
        }
        // `mail/img/{message}/{token}` -- what `sanitize::sanitize` writes
        // today.
        (Some("img"), Some(msg), Some(token), None) => {
            let msg = percent_decode(msg);
            let token = percent_decode(token);
            MailMessageId::parse(&msg).ok().map(|m| MailRoute::Img(token, m))
        }
        // `mail/img/{token}?m={message}` -- what a body sanitised before
        // this file's own change to the image address still carries; see
        // the module docs.
        (Some("img"), Some(token), None, None) => {
            let msg = query_param(request.uri().query().unwrap_or(""), "m")?;
            MailMessageId::parse(&msg).ok().map(|m| MailRoute::Img(percent_decode(token), m))
        }
        _ => None,
    }
}

/// A minimal `?key=value&…` reader. Everything this scheme's queries ever
/// carry is one id, so a full query-string crate would be a dependency for
/// one field; `percent_decode` undoes the one escaping a UUID could ever
/// pick up in transit.
pub(super) fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

pub(super) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) async fn serve_mail(
    session: Option<SessionHandle>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let Some(route) = parse_mail_route(request) else {
        return error(StatusCode::BAD_REQUEST, "not a mail address");
    };
    match session {
        Some(SessionHandle::Local(service)) => serve_mail_local(&service, route).await,
        Some(SessionHandle::Remote(remote)) => serve_mail_remote(&remote, route).await,
        None => error(StatusCode::INTERNAL_SERVER_ERROR, "application state is missing"),
    }
}

pub(super) async fn serve_mail_local(
    service: &std::sync::Arc<jatayu_service::Service>,
    route: MailRoute,
) -> Response<Vec<u8>> {
    let Some(vault) = service.get() else {
        return error(StatusCode::NOT_FOUND, "no vault is open");
    };
    // The same rule the blob route enforces: a locked vault answers nothing,
    // a rendered message least of all.
    if !vault.is_unlocked() {
        return error(StatusCode::FORBIDDEN, "vault is locked");
    }

    match route {
        MailRoute::Body(id) => {
            let svc = service.clone();
            let v = vault.clone();
            // Decrypting and rendering a body is real work; off the async
            // runtime's threads on the same reasoning `serve`'s blob path
            // is kept off the UI thread entirely.
            let result = jatayu_service::blocking(move || {
                let one_off = svc.remote_images_allowed_once(id);
                let allow_remote =
                    jatayu_service::mail::view::remote_images_allowed(&v, id, one_off)?;
                jatayu_service::mail::view::body_document(&v, id, allow_remote)
            })
            .await;
            match result {
                Ok(doc) => respond_body(doc),
                Err(e) => error_from(&e),
            }
        }
        MailRoute::Part(msg, identifier) => {
            let v = vault.clone();
            let result = jatayu_service::blocking(move || {
                jatayu_service::mail::view::part(&v, msg, &identifier)
            })
            .await;
            match result {
                Ok(served) => respond_bytes(
                    served.content_type,
                    served.bytes,
                    served.attachment,
                    served.filename,
                    "private, max-age=31536000, immutable",
                ),
                Err(e) => error_from(&e),
            }
        }
        MailRoute::Img(token, msg) => {
            let one_off = service.remote_images_allowed_once(msg);
            let client = match jatayu_service::http::public_client() {
                Ok(c) => c,
                Err(e) => return error_from(&e),
            };
            match service.remote_image(&vault, client, msg, &token, one_off).await {
                // Never cached -- see the server route's identical choice:
                // a placeholder answered before permission was granted must
                // not shadow the real picture once it is.
                Ok(served) => respond_bytes(
                    served.content_type,
                    served.bytes,
                    served.attachment,
                    served.filename,
                    "no-store",
                ),
                Err(e) => error_from(&e),
            }
        }
    }
}

#[cfg(desktop)]
/// One part of a message as bytes, for the save dialog
/// (`transfer::save_mail_part`). The same checks and the same two paths as
/// [`serve_mail_local`] and [`serve_mail_remote`], answering in a form with
/// nothing about a response in it.
pub(crate) async fn mail_part_bytes(
    session: SessionHandle,
    message: &str,
    identifier: &str,
) -> jatayu_service::error::CommandResult<Vec<u8>> {
    use jatayu_service::error::{CommandError, codes};
    let id = MailMessageId::parse(message)
        .map_err(|_| CommandError::new(codes::INVALID, "that is not a message id"))?;
    match session {
        SessionHandle::Local(service) => {
            let vault = service.require_unlocked()?;
            let identifier = identifier.to_string();
            let part = jatayu_service::blocking(move || {
                jatayu_service::mail::view::part(&vault, id, &identifier)
            })
            .await?;
            Ok(part.bytes)
        }
        SessionHandle::Remote(remote) => {
            Ok(remote.client.mail_part(&id.to_string(), identifier).await?.bytes)
        }
    }
}

async fn serve_mail_remote(
    remote: &std::sync::Arc<crate::remote::Remote>,
    route: MailRoute,
) -> Response<Vec<u8>> {
    match route {
        MailRoute::Body(id) => match remote.client.mail_body(&id.to_string()).await {
            Ok(body) => respond_body(jatayu_service::mail::view::BodyDocument {
                html: body.html,
                images_hidden: body.images_hidden,
            }),
            Err(e) => {
                tracing::warn!(%id, error = %e, "could not read a remote message body");
                error_from(&e)
            }
        },
        MailRoute::Part(msg, identifier) => {
            match remote.client.mail_part(&msg.to_string(), &identifier).await {
                Ok(served) => respond_bytes(
                    served.content_type,
                    served.bytes,
                    served.attachment,
                    served.filename,
                    "private, max-age=31536000, immutable",
                ),
                Err(e) => error_from(&e),
            }
        }
        MailRoute::Img(token, msg) => {
            match remote.client.mail_image(&token, &msg.to_string()).await {
                Ok(served) => respond_bytes(
                    served.content_type,
                    served.bytes,
                    served.attachment,
                    served.filename,
                    "no-store",
                ),
                Err(e) => error_from(&e),
            }
        }
    }
}

/// The `mail/body` response every path builds identically -- see
/// `jatayu-server/src/routes/mail.rs`'s `get_mail_body` for the HTTP twin of
/// this exact set of headers.
///
/// # Why this carries CORS headers at all
///
/// `jatayu://mail/…` is a different origin from the app's own
/// `tauri://localhost` (or `http://tauri.localhost` on Windows) document, so
/// `ui/src/lib/mailview.ts`'s `fetch()` of this address is a cross-origin
/// request even though both ends are this same application. Without
/// `Access-Control-Allow-Origin` the browser's CORS check throws the
/// response away before the caller ever sees it -- `tauri.conf.json`'s CSP
/// only decides whether the fetch is *attempted*, not whether its answer may
/// be *read*. `*` is safe here because nothing about the response depends on
/// who is asking: the data is already gated on the vault being unlocked
/// (see `serve_mail_local`, above), the scheme is local-only and never
/// reachable from a real network origin, and there is no cookie or
/// credential this response could leak that a `*` origin would expose. The
/// custom `x-mail-images-hidden` header additionally needs
/// `Access-Control-Expose-Headers` -- CORS hides every response header past
/// the small always-allowed set unless the server names it explicitly, so
/// without this line `res.headers.get('x-mail-images-hidden')` in
/// `mailview.ts` would read `null` and the "Images hidden — Show" bar would
/// never appear even once the fetch itself was unblocked.
pub(super) fn respond_body(doc: jatayu_service::mail::view::BodyDocument) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        // A rendered body is decided fresh every time -- whether images are
        // hidden can change between two requests for the same id -- so it
        // must never be believed from a cache.
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "x-mail-images-hidden")
        // Read by the interface's own `fetch()` of this address, never by
        // anything inside the sandboxed frame -- see `ui/src/lib/mailview.ts`.
        .header("x-mail-images-hidden", doc.images_hidden.to_string())
        .body(doc.html.into_bytes())
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not build a response"))
}

/// The `mail/part` and `mail/img` response both paths build identically.
///
/// Carries `Access-Control-Allow-Origin: *` for the same reason
/// [`respond_body`]'s doc explains -- an `<img src>`/`<video src>` load does
/// not need it (that is a "simple" cross-origin load, never subject to
/// CORS), but `mailview.ts` also reads a proxied image's response the same
/// way it reads a body's, so the same allowance applies.
pub(super) fn respond_bytes(
    content_type: String,
    bytes: Vec<u8>,
    attachment: bool,
    filename: Option<String>,
    cache_control: &str,
) -> Response<Vec<u8>> {
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header("x-content-type-options", "nosniff")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");
    if attachment {
        let name = filename.as_deref().unwrap_or("attachment");
        // A `"` in a stored filename must not close the quoted parameter
        // early and inject a second one -- swapped for `'` rather than
        // escaped, since `Content-Disposition`'s own quoting has no escape
        // this crate's dependencies already parse back out correctly.
        builder = builder.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", name.replace('"', "'")),
        );
    }
    builder
        .body(bytes)
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not build a response"))
}

#[cfg(test)]
mod mail_route_tests {
    use super::*;

    fn request(uri: &str) -> Request<Vec<u8>> {
        Request::builder().uri(uri).body(Vec::new()).expect("a test URI is always well formed")
    }

    /// Every URL used below is taken from a real [`sanitize::sanitize`] call
    /// rather than hand-built, so this exercises the same address the sync
    /// engine actually seals into a body -- see the module docs on why
    /// `parse_mail_route` is a pure function for exactly this reason. A
    /// real [`MailMessageId`] rather than an arbitrary `Message-ID` header,
    /// because that is what `MailMessageId::parse` -- and every production
    /// caller of this function -- actually expects.
    fn sanitized(html: &str, message_id: MailMessageId) -> jatayu_mail::sanitize::Sanitised {
        jatayu_mail::sanitize::sanitize(
            html,
            &jatayu_mail::sanitize::Rewrite::new(message_id.to_string()),
        )
    }

    /// Pulls the first `jatayu://...` address out of a sanitised
    /// document's `src="..."`, the same way a webview would resolve one.
    fn first_src(html: &str) -> &str {
        let start = html.find("src=\"jatayu://").expect("a rewritten src") + "src=\"".len();
        let end = html[start..].find('"').expect("a closing quote") + start;
        &html[start..end]
    }

    #[test]
    fn a_remote_images_new_path_shape_round_trips() {
        let message_id = MailMessageId::new();
        let out = sanitized(r#"<img src="https://cdn.example.com/logo.png">"#, message_id);
        let uri = first_src(&out.html);

        let route = parse_mail_route(&request(uri)).expect("a recognised mail route");
        match route {
            MailRoute::Img(token, msg) => {
                assert_eq!(msg, message_id);
                assert_eq!(token, out.remote_images[0].token);
            }
            other => panic!("expected Img, got {other:?}"),
        }
    }

    /// A body sanitised under the address's first shape -- the message id in
    /// a query parameter, not the path -- must still resolve, because a
    /// stored body is never rewritten after the fact. See the module docs.
    #[test]
    fn the_old_query_parameter_shape_still_parses() {
        let message_id = MailMessageId::new();
        let uri = format!("jatayu://mail/img/abc123?m={message_id}");
        let route = parse_mail_route(&request(&uri)).expect("a recognised mail route");
        match route {
            MailRoute::Img(token, msg) => {
                assert_eq!(token, "abc123");
                assert_eq!(msg, message_id);
            }
            other => panic!("expected Img, got {other:?}"),
        }
    }

    /// The bug this guards against: a `cid:` reference containing `=`, `$`,
    /// `/` and a space, percent-encoded by `sanitize::sanitize`'s own
    /// `path_segment`, has to decode back to exactly what the message's own
    /// MIME part carries -- `find_part` in `jatayu-service::mail::view`
    /// compares it against the raw, undecoded content id, so a route that
    /// decoded it wrongly (or not at all) would never find the part a
    /// message actually has.
    #[test]
    fn a_cid_with_characters_needing_escaping_round_trips() {
        let message_id = MailMessageId::new();
        let cid = "a=b$c/d e";
        let out = sanitized(&format!(r#"<img src="cid:{cid}">"#), message_id);
        let uri = first_src(&out.html);

        let route = parse_mail_route(&request(uri)).expect("a recognised mail route");
        match route {
            MailRoute::Part(msg, identifier) => {
                assert_eq!(msg, message_id);
                assert_eq!(identifier, cid);
            }
            other => panic!("expected Part, got {other:?}"),
        }
    }

    #[test]
    fn a_body_route_round_trips_through_the_message_id() {
        let message_id = MailMessageId::new();
        let uri = format!("jatayu://mail/body/{message_id}");
        let route = parse_mail_route(&request(&uri)).expect("a recognised mail route");
        assert!(matches!(route, MailRoute::Body(id) if id == message_id));
    }

    #[test]
    fn an_unrecognised_host_path_is_refused() {
        assert!(parse_mail_route(&request("jatayu://mail/nonsense")).is_none());
    }
}
