//! Finding a feed from an address somebody pasted. Pure: given what came
//! back from the address, say where the feed is.
//!
//! In order: if the bytes are a feed, that is the feed (the caller tries
//! [`super::parse::parse_feed`] first); if they are HTML, every
//! `<link rel="alternate">` whose type is RSS, Atom or JSON Feed; otherwise
//! [`fallback_paths`] on the same origin.
//!
//! Also the pure half of finding where a feed went once its address stops
//! answering: the moves already known, which pages to look on, and whether
//! what was found is the same publication.

use super::FoundFeed;
use dom_query::Document;
use reqwest::Url;

/// What a site's feed is most often called, tried in this order when its
/// page advertises none.
const FALLBACKS: &[&str] = &["/feed", "/rss", "/atom.xml", "/index.xml", "/feed.xml"];

/// Feeds known to have moved, checked by hand on 2026-12-24: where each used
/// to be (host and path, with no scheme, `www.` or trailing slash) and where it
/// is now. Feedly's search still offers the old addresses among its first
/// results, and the sites do not say where they went.
const MOVED: &[(&str, &str)] = &[
    ("technologyreview.com/rss/rss.aspx", "https://www.technologyreview.com/feed/"),
    ("forbes.com/healthcare/index.xml", "https://www.forbes.com/healthcare/feed/"),
    (
        "sciencemag.org/rss/current.xml",
        "https://www.science.org/action/showFeed?type=etoc&feed=rss&jc=science",
    ),
    ("news.cnet.com/8300-17938_105-1.xml", "https://www.cnet.com/rss/news/"),
    ("feeds.newscientist.com/science-news", "https://www.newscientist.com/feed/home/"),
];

/// Where the feed at `url` is now, if it is one of the known moves.
pub fn moved_to(url: &str) -> Option<&'static str> {
    let url = Url::parse(url.trim()).ok()?;
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let was = format!("{host}{}", url.path().trim_end_matches('/'));
    MOVED.iter().find(|(old, _)| *old == was).map(|(_, new)| *new)
}

/// Whether a status says a feed is no longer there. Not a refusal: a private
/// feed whose secret was changed answers `403`, and so does a site turning
/// apps away for an hour, and neither has moved.
pub fn has_left(status: Option<u16>) -> bool {
    matches!(status, Some(404 | 410))
}

/// Whether an address looks like one person's own, with a password or a token
/// in it, as a paid podcast's feed has. Better to take a public address for a
/// private one, whose feed is then not looked for, than the other way round.
pub fn is_private(url: &Url) -> bool {
    const SECRETS: &[&str] =
        &["auth", "key", "apikey", "api_key", "token", "secret", "sig", "signature", "pass"];
    let mut query = url.query_pairs();
    let mut path = url.path_segments().into_iter().flatten();
    !url.username().is_empty()
        || url.password().is_some()
        || query.any(|(name, value)| {
            SECRETS.contains(&name.to_ascii_lowercase().as_str()) || is_token(&value)
        })
        || path.any(|part| part.eq_ignore_ascii_case("private") || is_token(part))
}

/// Whether `part` of an address reads as made by a machine rather than named
/// by a person: a long run that mixes letters and digits, or capitals and
/// small letters over and over, or a UUID.
fn is_token(part: &str) -> bool {
    let run = |word: &str| {
        let digits = word.chars().filter(char::is_ascii_digit).count();
        let letters = word.chars().filter(char::is_ascii_alphabetic).count();
        let turns = word
            .as_bytes()
            .windows(2)
            .filter(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase())
            .count();
        word.len() >= 12 && ((digits >= 2 && letters >= 2) || turns >= 3)
    };
    let hex = part.chars().filter(char::is_ascii_hexdigit).count();
    let uuid = part.len() == 36 && hex == 32 && part.matches('-').count() == 4;
    uuid || part.split(['-', '_', '.', '%']).any(run)
}

/// Whether `url` is a site's front page.
pub fn is_front_page(url: &str) -> bool {
    Url::parse(url.trim()).is_ok_and(|url| matches!(url.path(), "" | "/") && url.query().is_none())
}

/// The page one directory up from `url`, when that is not the front page.
pub fn parent_page(url: &str) -> Option<String> {
    let url = Url::parse(url.trim()).ok()?;
    let (parent, _) = url.path().trim_end_matches('/').rsplit_once('/')?;
    if parent.is_empty() {
        return None;
    }
    Some(format!("{}{parent}/", url.origin().ascii_serialization()))
}

/// Whether two titles name the same publication: the same words whatever the
/// case and spacing, or one inside the other where the shorter is long enough
/// to mean something.
pub fn same_title(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let (a, b) = (plain(a), plain(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let inside = |short: &str, long: &str| short.chars().count() >= 6 && long.contains(short);
    a == b || inside(&a, &b) || inside(&b, &a)
}

/// Every feed an HTML page advertises, absolute, in document order, without
/// duplicates.
pub fn feed_links(html: &str, page_url: &str) -> Vec<FoundFeed> {
    let Ok(page) = Url::parse(page_url.trim()) else { return Vec::new() };
    let doc = Document::from(html);
    // A `<base href>` moves what the page's relative addresses are relative
    // to, exactly as it does for a browser.
    let base = doc.base_uri().and_then(|href| page.join(&href).ok()).unwrap_or(page);

    let links = doc.select("link");
    let mut found: Vec<FoundFeed> = Vec::new();
    for link in links.nodes() {
        let (Some(rel), Some(kind), Some(href)) =
            (link.attr("rel"), link.attr("type"), link.attr("href"))
        else {
            continue;
        };
        // `rel` is a list of words, and `type` can carry parameters.
        if !rel.split_ascii_whitespace().any(|word| word.eq_ignore_ascii_case("alternate")) {
            continue;
        }
        if !is_feed_type(kind.split(';').next().unwrap_or_default().trim()) {
            continue;
        }
        let Ok(url) = base.join(href.trim()) else { continue };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        let url = url.to_string();
        if found.iter().any(|feed| feed.url == url) {
            continue;
        }
        let title = link.attr("title").unwrap_or_default();
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        found.push(FoundFeed { url, title });
    }
    found
}

/// Is this the media type of a feed? `application/json` is on the list
/// because JSON Feed's first version used it, and is safe to take because
/// the caller only asks about links that say they are an alternate.
fn is_feed_type(kind: &str) -> bool {
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "application/rss+xml"
            | "application/atom+xml"
            | "application/feed+json"
            | "application/json"
            | "application/rdf+xml"
    )
}

/// The addresses worth trying when a page advertises nothing:
/// `/feed`, `/rss`, `/atom.xml`, `/index.xml`, `/feed.xml` on its origin.
pub fn fallback_paths(page_url: &str) -> Vec<String> {
    let Ok(page) = Url::parse(page_url.trim()) else { return Vec::new() };
    if !matches!(page.scheme(), "http" | "https") || page.host_str().is_none() {
        return Vec::new();
    }
    let origin = page.origin().ascii_serialization();
    FALLBACKS.iter().map(|path| format!("{origin}{path}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(feeds: &[FoundFeed]) -> Vec<(&str, &str)> {
        feeds.iter().map(|f| (f.url.as_str(), f.title.as_str())).collect()
    }

    /// The `<head>` of a WordPress site, which advertises more than one feed
    /// and a good deal that is not.
    const WORDPRESS: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>A Blog</title>
<link rel="stylesheet" href="/style.css" type="text/css">
<link rel="canonical" href="https://blog.example/">
<link rel="icon" href="/favicon.ico">
<link rel="alternate" type="application/rss+xml" title="A Blog &raquo; Feed"
  href="https://blog.example/feed/">
<link rel="alternate" type="application/rss+xml" title="A Blog &raquo; Comments Feed"
  href="https://blog.example/comments/feed/">
<link rel="alternate" type="application/json+oembed" href="https://blog.example/oembed?url=x">
<link rel="alternate" type="text/html" hreflang="fr" href="https://blog.example/fr/">
</head>
<body><p>Hello</p></body>
</html>"#;

    #[test]
    fn the_feeds_a_page_advertises_come_back_in_document_order_with_their_titles() {
        let feeds = feed_links(WORDPRESS, "https://blog.example/");
        assert_eq!(
            found(&feeds),
            [
                ("https://blog.example/feed/", "A Blog \u{bb} Feed"),
                ("https://blog.example/comments/feed/", "A Blog \u{bb} Comments Feed"),
            ]
        );
    }

    #[test]
    fn every_feed_type_counts_and_other_types_and_relations_do_not() {
        let html = r#"<head>
            <link rel="alternate" type="application/rss+xml" href="/a">
            <link rel="alternate" type="application/atom+xml" href="/b">
            <link rel="alternate" type="application/feed+json" href="/c">
            <link rel="alternate" type="application/json" href="/d">
            <link rel="alternate" type="application/rdf+xml" href="/e">
            <link rel="alternate" type="text/xml" href="/not-text-xml">
            <link rel="alternate" type="text/html" href="/not-html">
            <link rel="alternate" href="/no-type">
            <link rel="self" type="application/atom+xml" href="/not-self">
            <link rel="stylesheet" type="application/rss+xml" href="/not-a-stylesheet">
            <link type="application/rss+xml" href="/no-rel">
            <link rel="alternate" type="application/rss+xml">
            </head>"#;
        let urls: Vec<String> =
            feed_links(html, "https://x.example/").into_iter().map(|f| f.url).collect();
        assert_eq!(
            urls,
            [
                "https://x.example/a",
                "https://x.example/b",
                "https://x.example/c",
                "https://x.example/d",
                "https://x.example/e",
            ]
        );
    }

    #[test]
    fn rel_is_a_list_of_words_and_type_may_have_parameters_and_any_case() {
        let html = r#"<head>
            <link rel="ALTERNATE" type="Application/RSS+XML" href="/a">
            <link rel="home alternate" type="application/atom+xml; charset=utf-8" href="/b">
            <link rel="alternate  " type=" application/rss+xml " href="/c">
            </head>"#;
        let urls: Vec<String> =
            feed_links(html, "https://x.example/").into_iter().map(|f| f.url).collect();
        assert_eq!(urls, ["https://x.example/a", "https://x.example/b", "https://x.example/c"]);
    }

    #[test]
    fn relative_addresses_resolve_against_the_page() {
        let html = r#"<head>
            <link rel="alternate" type="application/rss+xml" href="/root.xml">
            <link rel="alternate" type="application/rss+xml" href="sibling.xml">
            <link rel="alternate" type="application/rss+xml" href="../up.xml">
            <link rel="alternate" type="application/rss+xml" href="//cdn.example/proto.xml">
            <link rel="alternate" type="application/rss+xml" href="https://other.example/abs.xml">
            </head>"#;
        let urls: Vec<String> = feed_links(html, "https://x.example/blog/2026/post.html?q=1#c")
            .into_iter()
            .map(|f| f.url)
            .collect();
        assert_eq!(
            urls,
            [
                "https://x.example/root.xml",
                "https://x.example/blog/2026/sibling.xml",
                "https://x.example/blog/up.xml",
                "https://cdn.example/proto.xml",
                "https://other.example/abs.xml",
            ]
        );
    }

    #[test]
    fn a_base_element_moves_what_relative_addresses_are_relative_to() {
        let html = r#"<html><head><base href="https://static.example/site/">
            <link rel="alternate" type="application/rss+xml" href="rss">
            </head><body></body></html>"#;
        let feeds = feed_links(html, "https://x.example/blog/");
        assert_eq!(found(&feeds), [("https://static.example/site/rss", "")]);
    }

    #[test]
    fn the_same_feed_twice_is_listed_once_by_its_first_title() {
        let html = r#"<head>
            <link rel="alternate" type="application/rss+xml" title="  Main
                feed " href="/feed">
            <link rel="alternate" type="application/atom+xml" title="Atom" href="/atom">
            <link rel="alternate" type="application/rss+xml" title="Main again"
                  href="https://x.example/feed">
            </head>"#;
        let feeds = feed_links(html, "https://x.example/");
        assert_eq!(
            found(&feeds),
            [("https://x.example/feed", "Main feed"), ("https://x.example/atom", "Atom")]
        );
    }

    #[test]
    fn an_address_that_is_not_a_web_address_is_not_a_feed() {
        let html = r#"<head>
            <link rel="alternate" type="application/rss+xml" href="feed://x.example/rss">
            <link rel="alternate" type="application/rss+xml" href="javascript:void(0)">
            <link rel="alternate" type="application/rss+xml" href="mailto:me@x.example">
            <link rel="alternate" type="application/rss+xml" href="http://[bad">
            </head>"#;
        assert!(feed_links(html, "https://x.example/").is_empty());
    }

    #[test]
    fn a_known_move_is_found_whatever_the_scheme_www_or_trailing_slash() {
        for old in [
            "http://www.technologyreview.com/rss/rss.aspx",
            "https://technologyreview.com/rss/rss.aspx/",
        ] {
            assert_eq!(moved_to(old), Some("https://www.technologyreview.com/feed/"), "{old}");
        }
        assert_eq!(
            moved_to("http://feeds.newscientist.com/science-news"),
            Some("https://www.newscientist.com/feed/home/")
        );
        assert_eq!(moved_to("https://www.technologyreview.com/feed/"), None);
        assert_eq!(moved_to("not a url"), None);
        // Nothing points at an address that has itself moved.
        for (_, new) in MOVED {
            assert_eq!(moved_to(new), None, "{new}");
        }
    }

    #[test]
    fn a_title_matches_itself_or_a_longer_one_around_it() {
        assert!(same_title("World  News", "world news"));
        assert!(same_title("Science Daily", "Science Daily - Top Stories"));
        assert!(same_title("The Verge: all posts", "The Verge"));
        assert!(!same_title("News", "World News"), "too short to mean anything");
        assert!(!same_title("World News", "HuffPost"));
        assert!(!same_title("", ""));
    }

    #[test]
    fn the_parent_page_is_one_directory_up_and_never_the_front_page() {
        let parent = |url| parent_page(url);
        assert_eq!(
            parent("https://x.example/healthcare/index.xml?a=1").as_deref(),
            Some("https://x.example/healthcare/")
        );
        assert_eq!(
            parent("https://x.example/a/b/feed/").as_deref(),
            Some("https://x.example/a/b/")
        );
        assert_eq!(parent("https://x.example/feed.xml"), None);
        assert_eq!(parent("https://x.example/"), None);
        assert!(is_front_page("https://x.example"));
        assert!(is_front_page("https://x.example/"));
        assert!(!is_front_page("https://x.example/news/world"));
        assert!(!is_front_page("https://x.example/?section=world"));
    }

    #[test]
    fn only_an_address_with_nothing_at_it_has_left() {
        assert!(has_left(Some(404)) && has_left(Some(410)));
        for status in [None, Some(401), Some(403), Some(429), Some(500), Some(503)] {
            assert!(!has_left(status), "{status:?}");
        }
    }

    #[test]
    fn an_address_with_a_secret_in_it_is_somebodys_own() {
        let private = |url: &str| is_private(&Url::parse(url).unwrap());
        for url in [
            "https://sam:pw@x.example/feed",
            "https://x.example/feed/private/abc.rss",
            "https://x.example/rss?token=abc",
            "https://x.example/rss?u=8f14e45fceea167a5a36",
            "https://x.example/f/8f14e45fceea167a5a36.rss",
            "https://x.example/f/hTyBqLmNoPaRsTuV/feed.xml",
            "https://x.example/f/550e8400-e29b-41d4-a716-446655440000",
        ] {
            assert!(private(url), "{url}");
        }
        for url in [
            "https://www.technologyreview.com/topnews.rss",
            "https://feeds.bbci.co.uk/news/world/rss.xml",
            "https://news.cnet.com/8300-17938_105-1.xml",
            "https://x.example/category/science-and-technology/2026/feed/",
            "https://x.example/action/showFeed?type=etoc&feed=rss&jc=science",
            "https://x.example/feeds/WorldNews.xml",
        ] {
            assert!(!private(url), "{url}");
        }
    }

    #[test]
    fn a_page_with_no_links_or_no_address_has_no_feeds() {
        assert!(feed_links("", "https://x.example/").is_empty());
        assert!(feed_links("<p>Plain page</p>", "https://x.example/").is_empty());
        let html = r#"<link rel="alternate" type="application/rss+xml" href="/feed">"#;
        assert!(feed_links(html, "").is_empty(), "nothing to resolve against");
        assert!(feed_links(html, "not a url").is_empty());
    }

    #[test]
    fn a_link_in_the_body_still_counts() {
        let html = r#"<html><body><p>Subscribe</p>
            <link rel="alternate" type="application/rss+xml" href="/feed"></body></html>"#;
        assert_eq!(feed_links(html, "https://x.example/").len(), 1);
    }

    #[test]
    fn the_fallbacks_are_the_usual_names_on_the_pages_origin() {
        let want = [
            "https://example.com/feed",
            "https://example.com/rss",
            "https://example.com/atom.xml",
            "https://example.com/index.xml",
            "https://example.com/feed.xml",
        ];
        // Only the origin matters: not the path, query or fragment.
        assert_eq!(fallback_paths("https://example.com"), want);
        assert_eq!(fallback_paths("https://Example.com/blog/post?x=1#top"), want);
        assert_eq!(fallback_paths("  https://example.com:443/a "), want);
    }

    #[test]
    fn a_fallback_keeps_the_scheme_and_a_port_that_is_not_the_default() {
        assert_eq!(fallback_paths("http://example.com/a")[0], "http://example.com/feed");
        let with_port = fallback_paths("https://example.com:8443/a");
        assert_eq!(with_port[4], "https://example.com:8443/feed.xml");
    }

    #[test]
    fn nothing_is_guessed_for_an_address_that_is_not_a_web_page() {
        for page in ["", "not a url", "/relative", "mailto:me@example.com", "file:///etc/hosts"] {
            assert!(fallback_paths(page).is_empty(), "{page:?}");
        }
    }
}
