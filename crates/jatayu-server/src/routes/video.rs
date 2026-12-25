//! The page between a window and a video playing in it.
//!
//! YouTube plays a video only on a page that says which website it is, so one
//! somebody pressed Play on plays in `https://getjatayu.app/watch/`
//! (`site/watch/`). The window does not frame that page itself. Whatever a
//! window's policy lets it frame, every frame in the window may go to, and one
//! kind holds a page the model wrote, with what it was given to draw: named in
//! `frame-src`, a website is somewhere such a page can send itself with all of
//! that in the address (see [`super::FILE_PAGE_POLICY`]). So the window frames
//! this page, which is the app's own, and this page alone may frame that one.
//!
//! It is the same for everybody and says nothing about anybody, so it is
//! answered with nobody signed in and with the vault locked. The app serves it
//! at `jatayu://video/` and the web app at [`VIDEO_PAGE_ROUTE`].

use axum::response::{IntoResponse, Response};

pub(crate) const VIDEO_PAGE_ROUTE: &str = "/web/video";

pub const VIDEO_PAGE: &str = include_str!("video.html");

/// What it may do: run the script written in it, and frame the player. No
/// `sandbox`, which its frames would inherit and YouTube's player will not
/// run in; it holds nothing a sandbox would be keeping from it.
pub const VIDEO_PAGE_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; frame-src https://getjatayu.app/watch/; form-action 'none'; \
    base-uri 'none'; frame-ancestors 'self'";

pub(crate) async fn get_video_page() -> Response {
    let headers = [
        ("content-type", "text/html; charset=utf-8"),
        ("content-security-policy", VIDEO_PAGE_POLICY),
        ("cache-control", "no-cache"),
    ];
    (headers, VIDEO_PAGE).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page and its policy name one place, and it is the same one.
    #[test]
    fn it_frames_the_player_and_nothing_else() {
        let far = |text: &str| -> Vec<String> {
            text.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ';'))
                .filter(|word| word.starts_with("https:"))
                .map(str::to_string)
                .collect()
        };
        assert_eq!(far(VIDEO_PAGE_POLICY), ["https://getjatayu.app/watch/"]);
        assert_eq!(far(VIDEO_PAGE), ["https://getjatayu.app/watch/#", "https://getjatayu.app"]);
        assert!(!VIDEO_PAGE.contains("http:"));
        assert!(VIDEO_PAGE.contains("self.origin === 'null'"), "not from a sandboxed page");
    }
}
