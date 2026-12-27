//! The `jatayu://` media protocol.
//!
//! Attachments are served over a custom scheme rather than inlined into the
//! document as `data:` URLs. That matters for more than tidiness:
//!
//! * A `data:` URL for a 400 MB video would be base64-encoded (+33%) into the
//!   entry's JSON, then re-encrypted and rewritten on every keystroke.
//! * `<video>` cannot seek a `data:` URL. Serving byte ranges is what makes
//!   scrubbing work, and it pairs with the chunked blob format so a seek
//!   decrypts two chunks instead of the whole file.
//!
//! The interesting decisions -- range parsing, response sizing, type sniffing
//! -- live in [`jatayu_core::media`] so they are testable without a
//! webview. This file is the adapter.
//!
//! # `jatayu://mail/…`
//!
//! Three more routes, dispatched on the request's *host* rather than its
//! path: `jatayu://mail/body/{id}`, `jatayu://mail/part/{msg}/{id}` and
//! `jatayu://mail/img/{msg}/{token}` -- exactly the addresses
//! `jatayu_mail::sanitize::sanitize` already wrote into a message's HTML
//! at sync time, and exactly the three functions
//! [`jatayu_service::mail::view`] exists to answer, so this file stays the
//! adapter it is for attachments: no rendering logic of its own, only
//! routing, headers, and the choice between a local vault and a remote one.
//! See that module's docs for what each answers and why; see
//! `jatayu-server/src/routes/` for the HTTP shape a remote vault
//! answers the identical three requests with.
//!
//! [`parse_mail_route`] also answers `mail/img/{token}?m={msg}` -- the
//! image address's first shape, with the message id in a query parameter
//! rather than the path. A body `sanitize::sanitize` already sealed into the
//! vault under that shape is never rewritten to the new one, so a route
//! that stopped understanding it would break every remote image in a
//! message synced before this file's own change to write the new shape.
//! Both parse to the same [`MailRoute::Img`]; nothing downstream of
//! [`parse_mail_route`] can tell which shape a request arrived in, or needs
//! to.
//!
//! Every id, token and content id this parses out of a path is
//! percent-decoded exactly once before anything compares it against
//! stored data -- `sanitize::sanitize`'s own `path_segment` is what encoded
//! it going in, for the same reason a `cid:` or a `Message-ID` header can
//! itself contain a character (`/`, a space, `=`) that would otherwise be
//! read as a second path segment or corrupt the URL outright. Comparing an
//! encoded path segment against a raw stored value -- a `cid:` from a
//! message's MIME parts, most importantly -- silently finds nothing rather
//! than the part that is actually there.
//!
//! # `jatayu://news/…`
//!
//! Two more, for the Feed, dispatched the same way: `jatayu://news/body/{story}`
//! and `jatayu://news/img/{story}/{token}`, answered by
//! [`jatayu_service::news::view`]. A story's body is drawn in the same
//! sandboxed `srcdoc` frame as a message's, so everything said below about
//! that frame holds for it too; what differs is only where the answer comes
//! from, and the one header -- `X-News-Images-Hidden`, `1` or `0` -- that
//! tells the interface a source has its pictures switched off.
//!
//! The body address takes a `?part=` -- `notes`, `transcript` or `summary` --
//! for the tabs of a story's pane: each is one document, in the same frame,
//! and no `part` (or one this does not know) is the whole body.
//!
//! A newsletter story's body is mail's own, drawn by
//! [`jatayu_service::mail::view`] on this route's behalf; its pictures are
//! addressed to `mail/img/…` and never reach `news/img/…`.
//!
//! ## Why `frame-src` had to change for this, and to exactly this
//!
//! `tauri.conf.json`'s CSP originally set `frame-src 'none'`: nothing this
//! application drew was ever allowed to embed another document, because
//! nothing needed to. A rendered message does -- `<iframe sandbox srcdoc>`
//! is the one wall between a stranger's HTML and the rest of this
//! application's DOM, per the plan's "Rendering a message".
//!
//! `srcdoc` makes this fiddlier to reason about than an ordinary `src`
//! would. There is no URL to check `frame-src` against -- a `srcdoc` child
//! navigates to `about:srcdoc`, not to anywhere `jatayu:` or `https:`
//! names -- and the CSP specification's own answer for what that means has
//! genuinely moved during this browser generation: an `about:srcdoc`
//! navigation is defined to inherit the *parent* document's origin and
//! policy, several engines historically let a `srcdoc` frame load even
//! under `frame-src 'none'` (`about:srcdoc` having nothing to match a
//! source list against, rather than failing closed), and the W3C's own CSP
//! working group has open issues on exactly this ambiguity as of this
//! writing. Relying on that leniency would mean this application's
//! embedding of untrusted HTML kept working by an accident of which engine
//! happens to be under the webview on a given platform, which is precisely
//! the sort of thing this file exists not to do.
//!
//! `frame-src 'self'` is the value that is correct under every reading of
//! the spec rather than only the lenient one: a `srcdoc` child's origin
//! *is* the parent's, by definition, so `'self'` is the narrowest source
//! expression that can ever match it, and it is what keeps the embedding
//! working even on an engine that enforces `frame-src` against
//! `about:srcdoc` strictly. It grants the child nothing on its own --
//! `frame-src` only ever decided *whether the parent may embed something*,
//! never what the embedded document may then do. What the child may do is
//! decided twice over, independently: the `sandbox` attribute on the
//! `<iframe>` tag itself (never `allow-scripts`, so there is no script
//! engine to appeal to no matter what a CSP says), and the `<meta
//! http-equiv="Content-Security-Policy">` [`jatayu_service::mail::view`]
//! writes into the document's own `<head>`. CSPs compose rather than
//! replace one another for a framed document -- the child is bound by the
//! *intersection* of its own policy and whatever it inherits from the
//! parent -- so the parent's broader `img-src` (`'self' jatayu: … data:
//! blob:`, for the rest of the application) can never loosen the message's
//! own, deliberately narrower one; it can only ever add restriction, never
//! remove it. Three independent walls, not one: a bug in any single layer
//! -- the sandbox attribute, the child's own CSP, or `frame-src` itself --
//! still leaves the other two standing.
//!
//! # `jatayu://video/`
//!
//! One page, the same for everybody and with no vault behind it: the frame a
//! video from YouTube plays in ([`jatayu_server::routes::VIDEO_PAGE`]), or
//! `http://jatayu.localhost/video/`. It frames the player on the project's
//! website, which the windows' own `frame-src` does not name -- see that
//! module for why a page stands between them.
//!
//! # `jatayu://files/…`
//!
//! One more, for the files catalog: `jatayu://files/file/{id}`, and
//! `http://jatayu.localhost/files/file/{id}` where a custom scheme has no
//! host of its own to carry `files` (see [`mail_path`]). It is the route a
//! picture, a film or a PDF in the Files app, a journal entry or a note is
//! drawn from. What is different from a blob's address is that a file is not
//! content-addressed:
//!
//! * **Its bytes can change under the same id** -- another program edits it in
//!   the folder, Syncthing replaces it -- so a response is never `immutable`.
//!   The interface adds `?v=` (the file's hash) to an address, and only an
//!   address that has one may be kept for a year; without it the webview asks
//!   again. The query is otherwise ignored.
//! * **Its type is the catalog's**, not sniffed from the bytes: a film's
//!   `video/quicktime` is not something its first bytes can be relied on to say.
//!   That is also why `harden` matters more here than anywhere: whatever type
//!   the catalog holds is what opening the address as a document would
//!   be told, and the sandbox is what makes that harmless.
//! * **A page is not a file.** `jatayu://files/page/{id}` (and
//!   `http://jatayu.localhost/files/page/{id}`) serves an interactive page the
//!   assistant wrote -- an infographic -- only for a file whose type is
//!   `text/html`, to be put in a frame with `sandbox="allow-scripts"`. It is
//!   answered under [`page_policy`] instead of [`DOCUMENT_POLICY`]: its own
//!   inline scripts may run and nothing may reach out, and the frame has an
//!   opaque origin, so it cannot call the shell. The twin of the server's
//!   `/v1/files/page/{id}`.
//! * **A small file is answered whole** even when nothing asked for a range
//!   (see [`jatayu_server::routes::file_plan`]), because a picture draws what
//!   it is sent and a `206` of the top of a photograph is a broken picture.
//!
//! Local vault: refused while locked, read off the async runtime through the
//! vault's facade (`file_len`, `read_file_range`), plain or sealed alike.
//! Remote vault: the server's identical route through the pinned client, with
//! the `Range` passed on untouched.

use jatayu_core::BlobId;
use jatayu_core::id::{FileId, MailMessageId, StoryId};
use jatayu_core::media;
use jatayu_service::news::view::BodyPart;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime};

use crate::state::{AppState, SessionHandle};

mod blob;
mod files;
mod mail;
mod news;

pub(crate) use blob::blob_to;
#[cfg(desktop)]
pub(crate) use blob::read_blob;
use blob::*;
use files::*;
#[cfg(desktop)]
pub(crate) use files::{FilePart, Refusal};
pub(crate) use files::{FileRoute, read_file};
pub(crate) use mail::mail_part_bytes;
use mail::*;
use news::*;

pub fn handle<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let app = app.clone();
    let session = app.try_state::<AppState>().map(|state| state.session());

    // `jatayu://mail/…` carries `mail` as the request's *host* --
    // `sanitize::sanitize` writes it that way -- which is what tells the
    // three mail routes apart from `jatayu://localhost/<blob id>` without
    // the two ever being able to collide on a path alone. See
    // [`mail_path`] for the second shape the same address takes where a
    // custom scheme has no host of its own to carry it.
    if mail_path(&request).is_some() {
        tauri::async_runtime::spawn(async move {
            responder.respond(harden(serve_mail(session, &request).await));
        });
        return;
    }

    // `jatayu://news/…`, the Feed's two, are told apart from a blob the
    // same way and for the same reason.
    if news_path(&request).is_some() {
        tauri::async_runtime::spawn(async move {
            responder.respond(harden(serve_news(session, &request).await));
        });
        return;
    }

    // `jatayu://video/`, the one page here that is not out of a vault.
    if is_video_page(&request) {
        responder.respond(video_page());
        return;
    }

    // `jatayu://files/…`, a file in the catalog, likewise. A page the
    // assistant wrote is answered under a policy of its own.
    if files_path(&request).is_some() {
        tauri::async_runtime::spawn(async move {
            if is_page_route(&request) {
                responder.respond(harden_page(serve_page(session, &request).await));
            } else {
                responder.respond(harden(serve_files(session, &request).await));
            }
        });
        return;
    }

    match session {
        // A vault on another machine. The bytes come over the same pinned
        // connection every command uses, with the `Range` passed through, so a
        // video seeks over a network exactly as it seeks off a disk -- and the
        // webview's content security policy is untouched, because the only
        // outbound connection is still one this process makes.
        Some(SessionHandle::Remote(remote)) => {
            tauri::async_runtime::spawn(async move {
                responder.respond(harden(serve_remote(&remote, &request).await));
            });
        }
        // A picture asked for at a width (`?w=`), for a slot narrower than it
        // is: made smaller, or the original when it is not a picture that can
        // be -- see `jatayu_service::Service::scaled_blob`.
        Some(SessionHandle::Local(service)) if asked_width(&request).is_some() => {
            tauri::async_runtime::spawn(async move {
                let response = match serve_scaled(&service, &request).await {
                    Some(scaled) => scaled,
                    None => tauri::async_runtime::spawn_blocking(move || serve(&app, &request))
                        .await
                        .unwrap_or_else(|_| {
                            error(StatusCode::INTERNAL_SERVER_ERROR, "couldn’t read the attachment")
                        }),
                };
                responder.respond(harden(response));
            });
        }
        _ => {
            // Reading media decrypts chunks off disk; keep it off the UI thread.
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(harden(serve(&app, &request)));
            });
        }
    }
}

/// The policy every `jatayu:` response carries, whatever it holds.
///
/// Tauri counts a document loaded from a scheme the application registered
/// as local, with the main window's whole IPC -- and what this scheme serves
/// is, in the end, whatever bytes somebody put into the vault: a mail
/// attachment that starts `<svg`, at an address anyone who chose those bytes
/// can work out. As an `<img>` or a `<video>`, which is all the interface
/// ever asks for, a response's policy does nothing at all; the only time it
/// applies is when one of these addresses is opened as a *document*. Then
/// `sandbox` gives it an opaque origin with no script, so there is nothing
/// left to call the shell with. `nosniff` keeps the declared type the type.
/// `navigation.rs` is the other half: the windows themselves refuse to go
/// anywhere a stranger names.
const DOCUMENT_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

fn harden(mut response: Response<Vec<u8>>) -> Response<Vec<u8>> {
    let headers = response.headers_mut();
    headers
        .insert(header::CONTENT_SECURITY_POLICY, header::HeaderValue::from_static(DOCUMENT_POLICY));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
    response
}

/// What an interactive page is answered under: the server's own policy for
/// it ([`jatayu_server::routes::FILE_PAGE_POLICY`]) with the windows that may
/// frame it named instead of `'self'`, which here would be this scheme.
fn page_policy() -> &'static str {
    static POLICY: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| framed_by_a_window(jatayu_server::routes::FILE_PAGE_POLICY));
    &POLICY
}

/// A policy the server frames a page under, for a page of this scheme.
fn framed_by_a_window(policy: &str) -> String {
    policy.replace(
        "frame-ancestors 'self'",
        "frame-ancestors tauri://localhost http://tauri.localhost https://tauri.localhost",
    )
}

/// Whether `request` is for the page a video plays in, in either of the two
/// shapes its address takes (see [`mail_path`]). Where there is no custom
/// scheme, wry hands `http://jatayu.localhost/video/` on as
/// `jatayu://localhost/video/`.
fn is_video_page(request: &Request<Vec<u8>>) -> bool {
    let path = request.uri().path().trim_matches('/');
    match request.uri().host() {
        Some("video") => path.is_empty(),
        Some("localhost" | "jatayu.localhost") => path == "video",
        _ => false,
    }
}

fn video_page() -> Response<Vec<u8>> {
    use jatayu_server::routes::{VIDEO_PAGE, VIDEO_PAGE_POLICY};
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_SECURITY_POLICY, framed_by_a_window(VIDEO_PAGE_POLICY))
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(VIDEO_PAGE.as_bytes().to_vec())
        .expect("a static response is always well formed")
}

/// [`harden`] for a page: the same `nosniff`, the page's own policy in place
/// of the one that forbids scripts, and no DNS prefetching, which no policy
/// covers and a name looked up could carry what the page holds.
fn harden_page(response: Response<Vec<u8>>) -> Response<Vec<u8>> {
    let mut response = harden(response);
    if let Ok(policy) = header::HeaderValue::from_str(page_policy()) {
        response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    response
        .headers_mut()
        .insert("x-dns-prefetch-control", header::HeaderValue::from_static("off"));
    response
}

fn error(status: StatusCode, message: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(message.as_bytes().to_vec())
        .expect("a static response is always well formed")
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    /// The page a video plays in is found at both of its addresses and at no
    /// blob's, may be framed by the app's windows alone, and is the only one
    /// here that may frame a website.
    #[test]
    fn the_page_a_video_plays_in_is_one_page() {
        let at = |uri: &str| Request::builder().uri(uri).body(Vec::new()).unwrap();
        for ok in ["jatayu://video/", "jatayu://localhost/video/", "http://jatayu.localhost/video/"]
        {
            assert!(is_video_page(&at(ok)), "{ok}");
        }
        for other in [
            "jatayu://video/page",
            "jatayu://localhost/0f3c",
            "http://jatayu.localhost/0f3c",
            "jatayu://files/video",
        ] {
            assert!(!is_video_page(&at(other)), "{other}");
        }
        let page = video_page();
        let policy = page.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(policy.contains("frame-src https://getjatayu.app/watch/;"), "{policy}");
        assert!(policy.contains("frame-ancestors tauri://localhost "), "{policy}");
        assert!(!DOCUMENT_POLICY.contains("https:") && !page_policy().contains("https://getj"));
    }

    /// A blob that is an SVG -- the shape a mail attachment can take at an
    /// address its sender can predict -- still answers as one, for an
    /// `<img>`, but opened as a document it would be sandboxed with no
    /// script. See [`DOCUMENT_POLICY`].
    #[test]
    fn every_response_is_sandboxed_as_a_document() {
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";
        let plan = media::plan(svg.len() as u64, None);
        for response in
            [harden(respond(plan, svg.to_vec())), harden(error(StatusCode::NOT_FOUND, "no"))]
        {
            let policy = response.headers().get(header::CONTENT_SECURITY_POLICY);
            let policy = policy.and_then(|v| v.to_str().ok()).unwrap_or_default();
            assert!(policy.split(';').any(|d| d.trim() == "sandbox"), "{policy}");
            assert!(policy.contains("default-src 'none'"), "{policy}");
            assert_eq!(
                response
                    .headers()
                    .get(header::X_CONTENT_TYPE_OPTIONS)
                    .and_then(|v| v.to_str().ok()),
                Some("nosniff")
            );
        }
    }
}
