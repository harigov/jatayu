//! Videos: finding one, and knowing one by its address.
//!
//! The assistant's `web_search` asks this for a video as [`super::images`]
//! is asked for a picture, and its `show_links` asks what an address on
//! YouTube is. Everything but the socket is here: the addresses asked, and
//! what the answers mean.
//!
//! # Why YouTube's own results page
//!
//! It is where the videos are, and it needs no key and no account, the rule
//! every outward lookup here keeps (see the parent module's "Which sources,
//! and why these"). YouTube's documented search interface needs a key from a
//! Google Cloud project, which is not something to ask of a person who wants
//! to see how a knot is tied. The cost is the one
//! [`Source::Web`](super::Source::Web) pays: this reads a page meant for a
//! browser, which can change without notice. It is asked as what it is, by
//! the name the app gives everywhere, and [`parse`] says so rather than
//! returning nonsense when the page is not one it can read. The caller then
//! asks the person's own web search for pages on YouTube instead.
//!
//! What a video is called is asked of oEmbed, the interface YouTube
//! publishes for exactly this, which also says whether the video exists and
//! may be played outside its site.
//!
//! # What leaves the machine
//!
//! The words searched for, or a video's id, to YouTube. Playing one is the
//! window's business and happens only when somebody presses Play.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use super::{encode, one_line, trim_summary};
use crate::error::{Error, Result};

/// What a [`LinkVideo::provider`](crate::agent::LinkVideo) names this as.
pub const YOUTUBE: &str = "youtube";

/// The most videos one search hands back.
pub const MAX_VIDEOS: usize = 20;

/// Longest a title is kept, in characters. YouTube allows a hundred.
const MAX_TITLE: usize = 200;

/// One video a search found.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoResult {
    pub id: String,
    pub title: String,
    /// The page the video is on -- see [`watch_url`].
    pub url: String,
    /// Who published it.
    pub channel: String,
    /// How long it runs. `None` for one that is live, or when nothing said.
    pub seconds: Option<u32>,
    /// When it was published, as YouTube words it: "4 years ago".
    pub published: String,
    /// How often it has been watched, as YouTube words it.
    pub views: String,
    /// The line or two of its description the search showed.
    pub summary: String,
}

/// A video, and where in it to start: what an address on YouTube comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoAddress {
    pub id: String,
    /// Seconds in, when the address names a moment.
    pub start: Option<u32>,
}

/// What YouTube says a video is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoDetails {
    pub title: String,
    pub channel: String,
}

/// Is this a YouTube video's id? Eleven characters of the URL-safe
/// alphabet, and nothing else: it is about to be put in an address.
pub fn is_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The page `id` is watched on, from `start` seconds in.
pub fn watch_url(id: &str, start: Option<u32>) -> String {
    match start.filter(|s| *s > 0) {
        Some(start) => format!("https://www.youtube.com/watch?v={id}&t={start}s"),
        None => format!("https://www.youtube.com/watch?v={id}"),
    }
}

/// The video `address` opens, if it opens one: every shape YouTube hands
/// out, and no other site however its address is dressed.
pub fn video_at(address: &str) -> Option<VideoAddress> {
    let url = Url::parse(address.trim()).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let mut path = url.path_segments()?.filter(|s| !s.is_empty());
    let query = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    let id = match host.as_str() {
        "youtu.be" => path.next()?.to_string(),
        "youtube.com"
        | "www.youtube.com"
        | "m.youtube.com"
        | "music.youtube.com"
        | "youtube-nocookie.com"
        | "www.youtube-nocookie.com" => match path.next()? {
            "watch" => query("v")?,
            "shorts" | "embed" | "live" | "v" => path.next()?.to_string(),
            _ => return None,
        },
        _ => return None,
    };
    let start = query("t")
        .or_else(|| query("start"))
        .or_else(|| url.fragment().and_then(|f| f.strip_prefix("t=")).map(ToString::to_string));
    is_id(&id).then(|| VideoAddress { id, start: start.and_then(|s| seconds_in(&s)) })
}

/// A moment as an address writes it: "90", "90s", "1m30s", "1h2m3s".
fn seconds_in(text: &str) -> Option<u32> {
    let text = text.trim().to_ascii_lowercase();
    if let Ok(seconds) = text.parse::<u32>() {
        return Some(seconds).filter(|s| *s > 0);
    }
    let (mut total, mut number) = (0u32, String::new());
    for c in text.chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let each = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        let n: u32 = std::mem::take(&mut number).parse().ok()?;
        total = total.checked_add(n.checked_mul(each)?)?;
    }
    (number.is_empty() && total > 0).then_some(total)
}

/// A length as a clock shows it, "1:04" or "1:02:03", in seconds.
fn seconds_on(clock: &str) -> Option<u32> {
    let parts: Vec<&str> = clock.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts
        .iter()
        .try_fold(0u32, |total, part| total.checked_mul(60)?.checked_add(part.trim().parse().ok()?))
}

/// The reverse: how long a video runs, as a clock shows it.
pub fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The address a search for `query` is asked at. `sp` is YouTube's own
/// filter for "videos", without which channels, playlists and mixes are
/// among the answers.
pub fn search_url(query: &str) -> Result<String> {
    let query = query.trim();
    if query.is_empty() {
        return Err(Error::Invalid("a video search needs something to search for".into()));
    }
    Ok(format!(
        "https://www.youtube.com/results?search_query={}&sp=EgIQAQ%253D%253D",
        encode(query)
    ))
}

/// What to look for to see how something is done. `stretch` says what a name
/// like "Kneeling hip flexor" leaves out.
pub fn how_to_query(name: &str, stretch: bool) -> String {
    let words: Vec<&str> =
        name.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).collect();
    let words = words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let missing = stretch && !words.to_lowercase().contains("stretch");
    format!("how to {words}{} proper form", if missing { " stretch" } else { "" })
}

/// The search for a video of how a step that is no exercise is done, from its
/// words.
pub fn step_query(what: &str) -> String {
    format!("how to {}", what.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `found`, the ones that show how `name` is done first: short enough to watch
/// between two sets, and about the thing itself. A search puts first what is
/// watched most, which is often half an hour of talk.
pub fn best_to_show(name: &str, found: Vec<VideoResult>) -> Vec<VideoResult> {
    let words = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 2)
            .map(str::to_string)
            .collect()
    };
    let wanted = words(name);
    let score = |place: usize, video: &VideoResult| -> i64 {
        let title = words(&video.title);
        let named = wanted.iter().filter(|w| title.contains(w)).count() as i64;
        let has = |list: &[&str]| title.iter().any(|w| list.contains(&w.as_str()));
        let length = match video.seconds {
            Some(10..=240) => 40,
            Some(241..=480) => 25,
            Some(481..=900) => 5,
            Some(_) => -30,
            None => -40,
        };
        let teaches = has(&["how", "form", "technique", "tutorial", "properly", "correctly"]);
        let other = has(&["workout", "routine", "challenge", "fails", "reaction", "versus"]);
        length + 60 * named / (wanted.len().max(1) as i64) + 15 * i64::from(teaches)
            - 25 * i64::from(other)
            - 3 * place as i64
    };
    let mut scored: Vec<(i64, VideoResult)> =
        found.into_iter().enumerate().map(|(i, v)| (score(i, &v), v)).collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, v)| v).collect()
}

/// The videos on a results page, in its order.
///
/// An error when the page carries no results data at all -- a consent page, a
/// check for robots, a redesign -- so that "YouTube would not say" and
/// "YouTube found nothing" can be told apart.
pub fn parse(html: &str) -> Result<Vec<VideoResult>> {
    const OPENS: &str = "ytInitialData = ";
    let unreadable = || Error::Invalid("YouTube's answer had no results in it".into());
    let at = html.find(OPENS).ok_or_else(unreadable)? + OPENS.len();
    // The object ends where its JSON does; whatever script follows it is not
    // read.
    let data = serde_json::Deserializer::from_str(&html[at..])
        .into_iter::<Value>()
        .next()
        .and_then(std::result::Result::ok)
        .filter(Value::is_object)
        .ok_or_else(unreadable)?;
    let mut found = Vec::new();
    collect(&data, &mut found);
    Ok(found)
}

/// Every `videoRenderer` under `value`, wherever the layout has put them.
/// The depth is bounded already: `serde_json` refuses anything nested past
/// 128.
fn collect(value: &Value, out: &mut Vec<VideoResult>) {
    if out.len() >= MAX_VIDEOS {
        return;
    }
    match value {
        Value::Array(items) => items.iter().for_each(|v| collect(v, out)),
        Value::Object(map) => {
            for (key, value) in map {
                if key != "videoRenderer" {
                    collect(value, out);
                } else if let Some(video) = read_video(value)
                    && !out.iter().any(|v| v.id == video.id)
                    && out.len() < MAX_VIDEOS
                {
                    out.push(video);
                }
            }
        }
        _ => {}
    }
}

fn read_video(value: &Value) -> Option<VideoResult> {
    let id = value.get("videoId")?.as_str().filter(|id| is_id(id))?.to_string();
    let title = text_at(value, "title");
    if title.is_empty() {
        return None;
    }
    let channel = ["ownerText", "longBylineText", "shortBylineText"]
        .iter()
        .map(|key| text_at(value, key))
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    let summary = value
        .get("detailedMetadataSnippets")
        .and_then(|s| s.get(0))
        .map(|s| text_at(s, "snippetText"))
        .unwrap_or_default();
    Some(VideoResult {
        url: watch_url(&id, None),
        id,
        title: cut(&title),
        channel: cut(&channel),
        seconds: seconds_on(&text_at(value, "lengthText")).filter(|s| *s > 0),
        published: cut(&text_at(value, "publishedTimeText")),
        views: cut(&text_at(value, "viewCountText")),
        summary: trim_summary(&summary),
    })
}

/// A run of YouTube's text: either `simpleText`, or `runs` of it to be put
/// back together.
fn text_at(value: &Value, key: &str) -> String {
    let Some(text) = value.get(key) else { return String::new() };
    let words = match text.get("simpleText").and_then(Value::as_str) {
        Some(simple) => simple.to_string(),
        None => text
            .get("runs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|run| run.get("text").and_then(Value::as_str))
            .collect(),
    };
    tidy(&words)
}

/// One line, with nothing in it nobody can see.
fn tidy(text: &str) -> String {
    one_line(&text.replace(super::is_invisible, ""))
}

fn cut(text: &str) -> String {
    text.chars().take(MAX_TITLE).collect()
}

/// The address oEmbed is asked at about one video.
pub fn details_url(id: &str) -> String {
    format!("https://www.youtube.com/oembed?format=json&url={}", encode(&watch_url(id, None)))
}

/// What oEmbed answered about one video.
pub fn parse_details(body: &str) -> Option<VideoDetails> {
    let value: Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| cut(&tidy(value.get(key).and_then(Value::as_str).unwrap_or_default()));
    let title = text("title");
    (!title.is_empty()).then(|| VideoDetails { title, channel: text("author_name") })
}

/// Pictures of a video, best first: a wide one most videos have, then a small
/// one every video has.
pub fn pictures(id: &str) -> [String; 2] {
    [
        format!("https://i.ytimg.com/vi/{id}/hq720.jpg"),
        format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
    ]
}

/// What the person's own web search is asked when YouTube would not answer.
pub fn elsewhere(query: &str) -> String {
    format!("{} site:youtube.com", query.trim())
}

/// A page the web search found, as the video it is; `None` for a page that is
/// not one.
pub fn from_page(result: &super::SearchResult) -> Option<VideoResult> {
    let video = video_at(&result.url)?;
    let title = tidy(&result.title);
    let title = title.strip_suffix(" - YouTube").unwrap_or(&title).trim();
    (!title.is_empty()).then(|| VideoResult {
        url: watch_url(&video.id, None),
        id: video.id,
        title: cut(title),
        summary: trim_summary(&tidy(&result.summary)),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A results page cut down to what is read, in the shape it had in
    /// December 2026: a script assigning one object, then more script.
    const PAGE: &str = r#"<html><script nonce="x">var ytInitialData = {"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[
        {"adSlotRenderer":{"title":{"simpleText":"An advert"}}},
        {"videoRenderer":{"videoId":"Q9NqGd7464U","title":{"runs":[{"text":"How to Tie the Most Useful Knot "},{"text":"in the World (Bowline)"}]},"longBylineText":{"runs":[{"text":"NightHawkInLight"}]},"ownerText":{"runs":[{"text":"NightHawkInLight"}]},"publishedTimeText":{"simpleText":"15 years ago"},"lengthText":{"simpleText":"1:18"},"viewCountText":{"simpleText":"15,287,517 views"},"detailedMetadataSnippets":[{"snippetText":{"runs":[{"text":"The "},{"text":"bowline","bold":true},{"text":" is the king of knots."}]}}]}},
        {"videoRenderer":{"videoId":"not an id","title":{"runs":[{"text":"Somewhere else"}]}}},
        {"videoRenderer":{"videoId":"Q9NqGd7464U","title":{"runs":[{"text":"The same one twice"}]}}},
        {"videoRenderer":{"videoId":"liveliveliv","title":{"runs":[{"text":"Harbour, live"}]},"viewCountText":{"runs":[{"text":"212"},{"text":" watching"}]}}}
        ]}}]}}}}};</script><script>if (window.ytcsi) {}</script></html>"#;

    #[test]
    fn a_short_one_about_the_exercise_comes_before_a_long_popular_one() {
        let video = |id: &str, title: &str, seconds: Option<u32>| VideoResult {
            id: id.into(),
            title: title.into(),
            seconds,
            ..Default::default()
        };
        let found = vec![
            video("talk", "How to Barbell Squat: the whole truth", Some(1900)),
            video("live", "Barbell squat, live", None),
            video("deadlift", "How to Deadlift with proper form", Some(90)),
            video("day", "Barbell squat leg day workout challenge", Some(300)),
            video("right", "Barbell Squat: proper form", Some(75)),
        ];
        let best = best_to_show("Barbell Squat", found);
        let order: Vec<&str> = best.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(order.len(), 5, "none is thrown away");
        assert_eq!(order[0], "right");
        assert!(order.iter().position(|o| *o == "live").unwrap() >= 2, "{order:?}");

        assert_eq!(how_to_query("Kneeling Hip Flexor", true), {
            "how to Kneeling Hip Flexor stretch proper form"
        });
        assert_eq!(how_to_query("Calf Stretch - Hands Against Wall", true), {
            "how to Calf Stretch Hands Against Wall proper form"
        });
        assert_eq!(step_query(" Descale  the machine "), "how to Descale the machine");
    }

    #[test]
    fn a_results_page_is_read_into_the_videos_on_it() {
        let found = parse(PAGE).unwrap();
        assert_eq!(found.len(), 2, "no advert, no made-up id, nothing twice: {found:#?}");
        let first = &found[0];
        assert_eq!(first.title, "How to Tie the Most Useful Knot in the World (Bowline)");
        assert_eq!(first.url, "https://www.youtube.com/watch?v=Q9NqGd7464U");
        assert_eq!(first.channel, "NightHawkInLight");
        assert_eq!(first.seconds, Some(78));
        assert_eq!(first.published, "15 years ago");
        assert_eq!(first.views, "15,287,517 views");
        assert_eq!(first.summary, "The bowline is the king of knots.");
        assert_eq!((found[1].seconds, found[1].views.as_str()), (None, "212 watching"));
    }

    #[test]
    fn a_page_that_is_not_results_is_an_error_and_no_results_is_not() {
        for page in ["", "<html>Before you continue to YouTube</html>", "ytInitialData = '\\x7b'"] {
            assert!(parse(page).is_err(), "{page}");
        }
        assert!(parse("var ytInitialData = {\"contents\":{}};").unwrap().is_empty());
    }

    /// The table is the interface's too, which has to know a video by its
    /// address before anybody is asked about it: `ui/src/lib/video/youtube.ts`,
    /// held to the same rows by `ui/scripts/video.test.mjs`.
    #[test]
    fn a_video_is_known_by_its_address_and_nothing_else_is() {
        #[derive(Deserialize)]
        struct Row {
            address: String,
            id: Option<String>,
            start: Option<u32>,
        }
        let table = include_str!("../../tests/fixtures/video-addresses.json");
        let rows: Vec<Row> = serde_json::from_str(table).unwrap();
        for Row { address, id, start } in rows {
            let wanted = id.map(|id| VideoAddress { id, start });
            assert_eq!(video_at(&address), wanted, "{address}");
        }
    }

    #[test]
    fn a_clock_is_read_and_written_the_same_way() {
        for (text, seconds) in [("0:48", 48), ("1:04", 64), ("1:02:03", 3723)] {
            assert_eq!(seconds_on(text), Some(seconds));
            assert_eq!(clock(seconds), text);
        }
        for text in ["", "LIVE", "48", "1:2:3:4"] {
            assert_eq!(seconds_on(text), None, "{text}");
        }
    }

    #[test]
    fn a_search_carries_the_words_and_nothing_else() {
        assert_eq!(
            search_url(" pad thai & rice ").unwrap(),
            "https://www.youtube.com/results?search_query=pad%20thai%20%26%20rice&sp=EgIQAQ%253D%253D"
        );
        assert!(search_url("  ").is_err());
    }

    #[test]
    fn a_videos_own_name_is_read_from_oembed() {
        let details = parse_details(
            r#"{"title":"How to\u202e Tie  a Knot","author_name":"NightHawkInLight","html":"<iframe>"}"#,
        );
        let details = details.unwrap();
        assert_eq!(details.title, "How to Tie a Knot", "nothing invisible, one line");
        assert_eq!(details.channel, "NightHawkInLight");
        assert_eq!(parse_details("Not Found"), None);
        assert_eq!(parse_details(r#"{"title":"  "}"#), None);
        assert!(details_url("Q9NqGd7464U").ends_with("watch%3Fv%3DQ9NqGd7464U"));
    }

    #[test]
    fn a_web_searchs_page_on_youtube_is_a_video_and_any_other_is_not() {
        let page = |url: &str| super::super::SearchResult {
            title: "Bowline in a minute - YouTube".into(),
            url: url.into(),
            ..Default::default()
        };
        let video = from_page(&page("https://m.youtube.com/watch?v=Q9NqGd7464U&t=5")).unwrap();
        assert_eq!(video.title, "Bowline in a minute");
        assert_eq!(video.url, "https://www.youtube.com/watch?v=Q9NqGd7464U");
        assert_eq!(from_page(&page("https://www.youtube.com/@knots")), None);
        assert_eq!(from_page(&page("https://example.com/watch?v=Q9NqGd7464U")), None);
    }
}
