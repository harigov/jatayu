//! Who is let in.
//!
//! A program on this computer needs the key too: anything that runs here can reach
//! a port here, a web page in a browser among them. A page is refused before its
//! key is looked at, by the `Origin` a browser puts on what it sends, and one that
//! has its own name point at this computer by the `Host`. There are no CORS headers,
//! so that a page could not read an answer either.

use crate::Shared;
use crate::refuse::Refused;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use jatayu_models::error::codes;
use jatayu_models::remote::wire;
use std::sync::Arc;
use std::time::Instant;

/// Let `request` through, or say why not. Everything goes through here.
pub(crate) async fn guard(
    State(shared): State<Arc<Shared>>,
    request: Request,
    next: Next,
) -> Response {
    let headers = request.headers();
    if !from_a_program(headers, shared.only_here) {
        return Refused::new(
            StatusCode::FORBIDDEN,
            codes::FORBIDDEN,
            "A web page cannot use the models on this computer.",
        )
        .into_response();
    }
    // Answered without a key: whether it is running, and nothing more.
    if request.uri().path() == "/health" {
        return next.run(request).await;
    }
    let key = shared.key.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !bearer(headers).is_some_and(|sent| same(sent, &key)) {
        return Refused::new(
            StatusCode::UNAUTHORIZED,
            codes::FORBIDDEN,
            "This needs the model server’s key, as a bearer token.",
        )
        .into_response();
    }
    let (method, path) = (request.method().clone(), request.uri().path().to_string());
    let started = Instant::now();
    let response = tokio::select! {
        response = next.run(request) => response,
        () = shared.stopped() => Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            codes::UNREACHABLE,
            "The model server has stopped.",
        )
        .into_response(),
    };
    let model = response.headers().get(wire::MODEL).and_then(|m| m.to_str().ok()).unwrap_or("");
    let (status, ms) = (response.status().as_u16(), started.elapsed().as_millis() as u64);
    if method == axum::http::Method::GET {
        tracing::debug!(%method, path, status, ms, "answered");
    } else {
        tracing::info!(%method, path, model, status, ms, "answered");
    }
    response
}

/// Whether this can have come from a program, not a page in a browser.
fn from_a_program(headers: &HeaderMap, only_here: bool) -> bool {
    let text = |name| headers.get(name).map(|v: &header::HeaderValue| v.to_str().unwrap_or("?"));
    // A program sends none. An app that is a page inside, or a page this computer
    // serves, says it is here.
    let origin =
        text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(is_here));
    let host = !only_here || text(header::HOST).is_none_or(is_here);
    origin && host
}

/// Whether `host`, with or without a port, is this computer by one of its own names.
fn is_here(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split([':', '/']).next().unwrap_or(""),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, key) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(key.trim())
}

/// Compared without stopping at the first difference, which would time it.
fn same(a: &str, b: &str) -> bool {
    !b.is_empty()
        && a.len() == b.len()
        && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (name.clone(), value.parse().unwrap())).collect()
    }

    #[test]
    fn a_web_page_is_not_a_program() {
        let allowed = |pairs: &[_], only_here| from_a_program(&headers(pairs), only_here);
        assert!(allowed(&[], true));
        assert!(allowed(&[(header::HOST, "localhost:7396")], true));
        assert!(allowed(&[(header::HOST, "[::1]:7396")], true));
        assert!(allowed(&[(header::ORIGIN, "http://127.0.0.1:3000")], true));
        for origin in
            ["https://example.com", "http://localhost.example.com", "null", "https://localhost"]
        {
            assert!(!allowed(&[(header::ORIGIN, origin)], false), "{origin}");
        }
        // A name of somebody else's that points here.
        assert!(!allowed(&[(header::HOST, "evil.example.com:7396")], true));
        // In a container it is called whatever the network calls it.
        assert!(allowed(&[(header::HOST, "models:7396")], false));
    }

    #[test]
    fn the_key_has_to_be_the_key() {
        let sent = |value: &str| {
            let headers = headers(&[(header::AUTHORIZATION, value)]);
            bearer(&headers).is_some_and(|key| same(key, "sesame"))
        };
        assert!(sent("Bearer sesame") && sent("bearer sesame"));
        for wrong in
            ["sesame", "Bearer", "Bearer ", "Bearer sesam", "Bearer sesamee", "Basic sesame"]
        {
            assert!(!sent(wrong), "{wrong}");
        }
        assert!(!same("", ""), "no key set is a key nobody has");
    }
}
