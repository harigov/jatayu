//! The `news/` addresses, the Feed's.

use super::*;

// ---- news ------------------------------------------------------------------

/// Which of the two `news/…` addresses a request named, with the story id
/// already parsed.
#[derive(Debug)]
enum NewsRoute {
    /// `news/body/{story}`, or one of its documents -- `?part=notes`,
    /// `?part=transcript`, `?part=summary` -- which is a pane's tab.
    Body(StoryId, BodyPart),
    /// `news/img/{story}/{token}`.
    Img(StoryId, String),
}

/// The `body/…` or `img/…` remainder of a news address, in whichever of its
/// two shapes this platform's webview produced -- or `None` for a request
/// that is not a news address at all. See [`mail_path`] for why there are two.
pub(super) fn news_path(request: &Request<Vec<u8>>) -> Option<String> {
    let path = request.uri().path().trim_start_matches('/');
    if request.uri().host() == Some("news") {
        return Some(path.to_string());
    }
    path.strip_prefix("news/").map(str::to_string)
}

/// Parses `request`'s path into a [`NewsRoute`], with every segment
/// percent-decoded exactly once, as [`parse_mail_route`] does. A pure
/// function of the request, so a test can drive it with the address the
/// sanitiser writes into a body.
fn parse_news_route(request: &Request<Vec<u8>>) -> Option<NewsRoute> {
    let path = news_path(request)?;
    let mut segments = path.split('/');
    match (segments.next(), segments.next(), segments.next(), segments.next()) {
        (Some("body"), Some(story), None, None) => {
            let story = StoryId::parse(&percent_decode(story)).ok()?;
            // A part this does not know is the whole body, as none is: an
            // address from a newer interface still shows something.
            let part = query_param(request.uri().query().unwrap_or(""), "part")
                .map_or(BodyPart::Whole, |part| BodyPart::parse(&part));
            Some(NewsRoute::Body(story, part))
        }
        (Some("img"), Some(story), Some(token), None) => {
            let story = StoryId::parse(&percent_decode(story)).ok()?;
            Some(NewsRoute::Img(story, percent_decode(token)))
        }
        _ => None,
    }
}

pub(super) async fn serve_news(
    session: Option<SessionHandle>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let Some(route) = parse_news_route(request) else {
        return error(StatusCode::BAD_REQUEST, "not a news address");
    };
    match session {
        Some(SessionHandle::Local(service)) => serve_news_local(&service, route).await,
        Some(SessionHandle::Remote(remote)) => serve_news_remote(&remote, route).await,
        None => error(StatusCode::INTERNAL_SERVER_ERROR, "application state is missing"),
    }
}

async fn serve_news_local(
    service: &std::sync::Arc<jatayu_service::Service>,
    route: NewsRoute,
) -> Response<Vec<u8>> {
    let Some(vault) = service.get() else {
        return error(StatusCode::NOT_FOUND, "no vault is open");
    };
    // The same rule the blob and mail routes enforce.
    if !vault.is_unlocked() {
        return error(StatusCode::FORBIDDEN, "vault is locked");
    }

    match route {
        NewsRoute::Body(id, part) => {
            let v = vault.clone();
            // Off the async runtime's threads, on `serve_mail_local`'s reasoning.
            let result = jatayu_service::blocking(move || {
                jatayu_service::news::view::body_document(&v, id, part)
            })
            .await;
            match result {
                Ok(doc) => respond_news_body(doc),
                Err(e) => error_from(&e),
            }
        }
        NewsRoute::Img(story, token) => {
            let client = match jatayu_service::http::public_client() {
                Ok(c) => c,
                Err(e) => return error_from(&e),
            };
            match service.story_image(&vault, client, story, &token).await {
                // Never cached, as mail's are not: a pixel answered while a
                // source had its pictures off must not shadow the real one
                // once they are switched on.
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

async fn serve_news_remote(
    remote: &std::sync::Arc<crate::remote::Remote>,
    route: NewsRoute,
) -> Response<Vec<u8>> {
    match route {
        NewsRoute::Body(id, part) => match remote.client.news_body(&id.to_string(), part).await {
            Ok(body) => respond_news_body(jatayu_service::mail::view::BodyDocument {
                html: body.html,
                images_hidden: body.images_hidden,
            }),
            Err(e) => {
                tracing::warn!(%id, error = %e, "could not read a remote story body");
                error_from(&e)
            }
        },
        NewsRoute::Img(story, token) => {
            match remote.client.news_image(&story.to_string(), &token).await {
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

/// The `news/body` response both paths build identically -- see
/// `jatayu-server/src/routes/news.rs`'s `get_news_body` for the HTTP twin.
///
/// [`respond_body`]'s, with the Feed's own header. It carries CORS headers for
/// the reason that function's doc gives: the interface's `fetch()` of this
/// address is a cross-origin request, and without
/// `Access-Control-Expose-Headers` it could not read `X-News-Images-Hidden`
/// to know whether to offer to show the pictures.
fn respond_news_body(doc: jatayu_service::mail::view::BodyDocument) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "x-news-images-hidden")
        .header("x-news-images-hidden", if doc.images_hidden { "1" } else { "0" })
        .body(doc.html.into_bytes())
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not build a response"))
}

#[cfg(test)]
mod news_route_tests {
    use super::*;

    fn request(uri: &str) -> Request<Vec<u8>> {
        Request::builder().uri(uri).body(Vec::new()).expect("a test URI is always well formed")
    }

    #[test]
    fn a_body_route_round_trips_through_the_story_id() {
        let story = StoryId::new();
        let uri = format!("jatayu://news/body/{story}");
        let route = parse_news_route(&request(&uri)).expect("a recognised news route");
        assert!(matches!(route, NewsRoute::Body(id, BodyPart::Whole) if id == story));
    }

    #[test]
    fn a_body_route_carries_the_part_it_asks_for() {
        let story = StoryId::new();
        for (query, want) in [
            ("?part=notes", BodyPart::Notes),
            ("?part=transcript", BodyPart::Transcript),
            ("?part=summary", BodyPart::Summary),
            ("?part=Summary", BodyPart::Summary),
            // Anything else is the whole body, as no part is.
            ("?part=", BodyPart::Whole),
            ("?part=nonsense", BodyPart::Whole),
            ("?other=notes", BodyPart::Whole),
            ("?x=1&part=transcript", BodyPart::Transcript),
        ] {
            let uri = format!("jatayu://news/body/{story}{query}");
            let route = parse_news_route(&request(&uri)).expect("a recognised news route");
            assert!(
                matches!(route, NewsRoute::Body(id, part) if id == story && part == want),
                "{query}: {route:?}"
            );
        }
    }

    /// The Windows and Android shape, where the host is not `news` but the
    /// first path segment, and the part rides after the path all the same.
    #[test]
    fn the_part_rides_the_windows_shape_of_the_address_too() {
        let story = StoryId::new();
        let uri = format!("http://jatayu.localhost/news/body/{story}?part=transcript");
        let route = parse_news_route(&request(&uri));
        assert!(matches!(route, Some(NewsRoute::Body(id, BodyPart::Transcript)) if id == story));
    }

    /// A query is not a path: `?part=` makes neither a second route nor a
    /// way past the one-segment rule.
    #[test]
    fn a_part_does_not_make_a_malformed_body_address_acceptable() {
        let story = StoryId::new();
        let extra = format!("jatayu://news/body/{story}/extra?part=notes");
        assert!(parse_news_route(&request(&extra)).is_none());
        assert!(parse_news_route(&request("jatayu://news/body/not-an-id?part=notes")).is_none());
        // And an image address has no part to take.
        let uri = format!("jatayu://news/img/{story}/tok?part=notes");
        assert!(matches!(
            parse_news_route(&request(&uri)),
            Some(NewsRoute::Img(id, token)) if id == story && token == "tok"
        ));
    }

    #[test]
    fn an_image_route_carries_its_story_and_its_token() {
        let story = StoryId::new();
        let uri = format!("jatayu://news/img/{story}/9f2c0a");
        let route = parse_news_route(&request(&uri)).expect("a recognised news route");
        match route {
            NewsRoute::Img(id, token) => {
                assert_eq!(id, story);
                assert_eq!(token, "9f2c0a");
            }
            other => panic!("expected Img, got {other:?}"),
        }
    }

    /// Where a custom scheme has no host of its own to ride, `news` is the
    /// first path segment -- the shape `mail_path` documents.
    #[test]
    fn a_page_address_is_its_own_route_and_a_file_address_is_not_one() {
        let id = FileId::new();
        let page = request(&format!("jatayu://files/page/{id}?v=abc"));
        assert!(is_page_route(&page));
        assert_eq!(parse_page_route(&page), Some(FileRoute { id, version: Some("abc".into()) }));
        // Neither reads as the other, so a page cannot be asked for as a file
        // nor a file as a page.
        assert_eq!(parse_files_route(&page), None);
        let file = request(&format!("jatayu://files/file/{id}"));
        assert!(!is_page_route(&file));
        assert_eq!(parse_page_route(&file), None);
        let windows = request(&format!("http://jatayu.localhost/files/page/{id}"));
        assert!(is_page_route(&windows));
        assert_eq!(parse_page_route(&windows), Some(FileRoute { id, version: None }));
    }

    #[test]
    fn a_page_may_run_its_scripts_but_no_other_response_may() {
        fn header_of<'a>(response: &'a Response<Vec<u8>>, name: &str) -> Option<&'a str> {
            response.headers().get(name).and_then(|v| v.to_str().ok())
        }
        let page = harden_page(Response::builder().body(Vec::new()).unwrap());
        let policy = header_of(&page, "content-security-policy").unwrap();
        assert!(policy.starts_with("sandbox allow-scripts;"), "{policy}");
        assert!(policy.contains("connect-src 'none'"), "{policy}");
        assert!(policy.contains("frame-ancestors tauri://localhost"), "{policy}");
        assert!(!policy.contains("allow-same-origin"), "{policy}");
        assert_eq!(header_of(&page, "x-content-type-options"), Some("nosniff"));
        let other = harden(Response::builder().body(Vec::new()).unwrap());
        assert_eq!(header_of(&other, "content-security-policy"), Some(DOCUMENT_POLICY));
    }

    #[test]
    fn the_windows_shape_of_the_address_parses_too() {
        let story = StoryId::new();
        let uri = format!("http://jatayu.localhost/news/img/{story}/abc");
        let route = parse_news_route(&request(&uri)).expect("a recognised news route");
        assert!(matches!(route, NewsRoute::Img(id, token) if id == story && token == "abc"));
        let uri = format!("http://jatayu.localhost/news/body/{story}");
        let route = parse_news_route(&request(&uri));
        assert!(matches!(route, Some(NewsRoute::Body(id, BodyPart::Whole)) if id == story));
    }

    #[test]
    fn a_token_is_percent_decoded_once() {
        let story = StoryId::new();
        let uri = format!("jatayu://news/img/{story}/a%2Fb");
        match parse_news_route(&request(&uri)) {
            Some(NewsRoute::Img(_, token)) => assert_eq!(token, "a/b"),
            other => panic!("expected Img, got {other:?}"),
        }
    }

    #[test]
    fn what_is_not_a_news_address_is_refused() {
        assert!(parse_news_route(&request("jatayu://news/nonsense")).is_none());
        assert!(parse_news_route(&request("jatayu://news/body/not-an-id")).is_none());
        assert!(parse_news_route(&request("jatayu://news/body")).is_none());
        let story = StoryId::new();
        let extra = format!("jatayu://news/body/{story}/extra");
        assert!(parse_news_route(&request(&extra)).is_none());
        // Mail's addresses are not news's, and the reverse.
        assert!(parse_news_route(&request(&format!("jatayu://mail/body/{story}"))).is_none());
        assert!(news_path(&request("jatayu://localhost/0123abcd")).is_none());
    }

    #[test]
    fn the_body_response_says_whether_pictures_are_hidden() {
        for (hidden, header_value) in [(true, "1"), (false, "0")] {
            let response = respond_news_body(jatayu_service::mail::view::BodyDocument {
                html: "<p>hi</p>".into(),
                images_hidden: hidden,
            });
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.headers().get("x-news-images-hidden").and_then(|v| v.to_str().ok()),
                Some(header_value)
            );
            // Readable by the interface's own `fetch()`.
            assert_eq!(
                response
                    .headers()
                    .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
                    .and_then(|v| v.to_str().ok()),
                Some("x-news-images-hidden")
            );
        }
    }
}
