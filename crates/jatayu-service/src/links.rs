//! Links and videos shown in a conversation: the assistant's `show_links`.
//!
//! The assistant finds things with the tools it has -- a web search, a video
//! search, a page it read -- and this is how it hands one over. A link in a
//! reply's words is an address to decide about; a card says what is at the
//! other end, with a picture, a price when it is for sale, and a player when
//! it is a video. Any address will do. What a site is worth asking for is
//! worked out here, so a tool that finds a new kind of thing needs nothing
//! new to show it.
//!
//! # What leaves the machine, and when
//!
//! Showing a page asks for that page once, as reading it would, and for the
//! one picture it names. A page that gives no picture has its title looked
//! up in the picture search `search_images` uses, and only a picture that is
//! on that very page is taken. A video is asked about at YouTube by its id.
//! All of it happens while the card is made: the picture is then kept in the
//! vault, encrypted, and the conversation can be read ever after without
//! anybody being asked for anything. Playing a video is another matter, and
//! happens only when somebody presses Play -- see `docs/design.md`.
//!
//! # Why an address must have been found
//!
//! Making a card fetches its page, so an address is a message to whoever
//! runs the site, and the model writes the address. The gate therefore
//! refuses one the model put together itself wherever `read_web_page` would
//! stop to ask -- see `ConfirmGate::made_up_link`. It refuses rather than
//! asks because nobody needs a question about a card: an address the model
//! is sure of can go in the reply as an ordinary link, and is opened only if
//! they press it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jatayu_assistant::tools::Effect;
use jatayu_core::Vault;
use jatayu_core::agent::{LinkCard, LinkVideo};
use jatayu_core::id::BlobId;
use jatayu_core::text::one_line_ellipsized;
use jatayu_core::websearch::links::{self as rules, PageCard};
use jatayu_core::websearch::video_book::KnownVideo;
use jatayu_core::websearch::videos::{self, VideoAddress, VideoDetails, VideoResult};
use rig_agent::core::tool::{PortableDynamicTool, ToolExecutionError, ToolOutput};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::service_tools::{Gate, ServiceTool};
use crate::error::{CommandError, CommandResult, codes};
use crate::service::blocking;
use crate::{covers, http, webpage, websearch};

/// The tool.
pub(crate) const SHOW_LINKS: &str = "show_links";

/// The most one call shows. More than this is a list of search results,
/// which is what the assistant is there to have read for them.
pub(crate) const MAX_LINKS: usize = 6;

/// How long a site has to answer before its card is made without it. The
/// reply waits for this.
const PAGE_TIMEOUT: Duration = Duration::from_secs(6);

/// How long a picture has, from the page or from the search that stands in
/// for it.
const PICTURE_TIMEOUT: Duration = Duration::from_secs(5);

/// Longest a title and a note are kept, in characters: what a card has room
/// for.
const MAX_TITLE: usize = 160;
const MAX_NOTE: usize = 200;

/// The videos a turn's searches found, by id, so that a card for one can say
/// how long it runs: the search knows, and what YouTube answers about a
/// single video leaves it out.
pub(crate) type FoundVideos = Arc<Mutex<HashMap<String, VideoResult>>>;

/// What is so about the tool: see [`ServiceTool`].
pub(crate) const SPECS: &[ServiceTool] =
    &[ServiceTool::new(SHOW_LINKS, Effect::Read, Gate::Found, shown_line)];

/// "2 videos and a link": what its card says.
fn shown_line(_: &str, result: &Value) -> String {
    let cards = cards_of(SHOW_LINKS, result);
    let videos = cards.iter().filter(|c| c.video.is_some()).count();
    let count = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {one}s")),
    };
    [count(videos, "video"), count(cards.len() - videos, "link")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" and ")
}

/// One thing the assistant asked to show.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Asked {
    url: String,
    title: String,
    note: String,
}

/// What a call came to: the cards, and what could not be made into one.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    links: Vec<LinkCard>,
    missed: Vec<Missed>,
}

/// An address there is nothing to show for, and why, for the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Missed {
    url: String,
    why: String,
}

/// The cards a successful call made, for the panel and the thread. Empty for
/// any other tool.
pub(crate) fn cards_of(name: &str, result: &Value) -> Vec<LinkCard> {
    if name != SHOW_LINKS {
        return Vec::new();
    }
    Shown::deserialize(result).map(|shown| shown.links).unwrap_or_default()
}

/// What the model is handed in place of the cards: what is on the person's
/// screen, in words, and what is not there.
///
/// Less than the cards hold. It has no use for a picture's id, and one it
/// was given would find its way into a reply.
///
/// `spoken` is whether this is being talked, where there may be no window
/// with the conversation in it in front of them: the corner's card shows no
/// links, and a phone may be at an ear.
pub(crate) fn for_model(result: &Value, spoken: bool) -> Value {
    let shown = Shown::deserialize(result).unwrap_or_default();
    let links: Vec<Value> = shown
        .links
        .iter()
        .map(|card| {
            let mut line = serde_json::json!({ "title": card.title, "site": card.site });
            if !card.by.is_empty() {
                line["by"] = card.by.clone().into();
            }
            if let Some(price) = &card.price {
                line["price"] = format!("{} {}", price.amount, price.currency).into();
            }
            if let Some(video) = &card.video {
                line["plays_here"] = true.into();
                if let Some(seconds) = video.seconds {
                    line["length"] = videos::clock(seconds).into();
                }
            }
            line
        })
        .collect();
    let note = if spoken {
        "These are in this conversation in the app, in this order, for when they look at it: they \
         may have only your voice now. So say what they would learn from them, and that they are \
         there."
    } else {
        "These are on their screen with your reply, in this order. Do not repeat their addresses \
         or list them again; say what matters about them."
    };
    let mut answer = serde_json::json!({ "shown": links, "note": note });
    if !shown.missed.is_empty() {
        answer["not_shown"] = serde_json::json!(shown.missed);
    }
    answer
}

/// The addresses a call asks to show, as written.
pub(crate) fn addresses(arguments: &Value) -> Vec<&str> {
    let items = arguments.get("items").and_then(Value::as_array);
    items.into_iter().flatten().filter_map(|i| i.get("url").and_then(Value::as_str)).collect()
}

/// Whether showing `address` asks nobody but YouTube about a video. Such an
/// address is not held to where it came from: all the model could send in it
/// is eleven characters, to YouTube, which answers only for a video there is.
pub(crate) fn is_video(address: &str) -> bool {
    videos::video_at(address).is_some()
}

/// Show links and videos with the reply.
pub(crate) fn tool(vault: Arc<Vault>, found: FoundVideos) -> PortableDynamicTool {
    PortableDynamicTool::new(
        SHOW_LINKS,
        "Show links and videos in the conversation, as cards drawn with your reply: a video \
         plays right there, and a page has its picture and price. Use it when seeing or opening \
         the thing helps more than words: how to do something with their hands, a trailer, a \
         talk or a song; products you recommend or compare; an article, a recipe or a place \
         worth opening. Not for a quick fact, and not to show your sources. Search first, choose, \
         and show the few that are worth their time: one good one beats six. Addresses exactly \
         as web_search or a page gave them, never from memory. Then write your reply, about them \
         and without their addresses.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "items": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_LINKS,
                    "description": "What to show, best first.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "url": { "type": "string", "description": "The address, as found." },
                            "title": {
                                "type": "string",
                                "description": "What it is, in a few words: the product's or \
                                                the article's name, without the site's.",
                            },
                            "note": {
                                "type": "string",
                                "description": "Why this one, in under ten words. Leave it out \
                                                when the title says enough.",
                            },
                        },
                        "required": ["url", "title"],
                        "additionalProperties": false,
                    },
                },
            },
            "required": ["items"],
            "additionalProperties": false,
        }),
        move |arguments: Value| {
            let (vault, found) = (vault.clone(), found.clone());
            Box::pin(async move {
                let items = arguments.get("items").cloned().unwrap_or_default();
                let asked: Vec<Asked> = serde_json::from_value(items).map_err(|_| {
                    ToolExecutionError::invalid_args(
                        "show_links: `items` is a list of { url, title, note }",
                    )
                })?;
                let shown = show(&vault, &found, asked).await;
                if shown.links.is_empty() {
                    return Err(ToolExecutionError::other(nothing_to_show(&shown.missed)));
                }
                Ok(ToolOutput::json(serde_json::to_value(&shown).unwrap_or_default()))
            })
        },
    )
}

fn nothing_to_show(missed: &[Missed]) -> String {
    let why: Vec<String> = missed.iter().map(|m| format!("{}: {}", m.url, m.why)).collect();
    if why.is_empty() {
        return "show_links: `items` has nothing in it".into();
    }
    format!("nothing was shown. {}", why.join(" "))
}

/// Make each card, all at once: videos first and then pages, which is how they
/// are drawn, each in the order asked for. The same thing twice is shown once.
async fn show(vault: &Arc<Vault>, found: &FoundVideos, asked: Vec<Asked>) -> Shown {
    let mut seen = std::collections::HashSet::new();
    let asked = asked.into_iter().filter(|item| {
        let same = videos::video_at(&item.url).map_or_else(|| item.url.trim().into(), |v| v.id);
        seen.insert(same)
    });
    let made =
        futures::future::join_all(asked.take(MAX_LINKS).map(|item| card(vault, found, item))).await;
    let mut shown = Shown::default();
    for one in made {
        match one {
            Ok(card) => shown.links.push(card),
            Err(missed) => shown.missed.push(missed),
        }
    }
    shown.links = as_drawn(shown.links);
    shown
}

/// `cards` in the order they are on the screen, whatever order they were
/// shown in: videos first and then pages, the same address once. The other
/// half of `shownLinks` and `sortLinks` in the interface: "the second one"
/// has to be the second to both.
pub(crate) fn as_drawn<C: std::borrow::Borrow<LinkCard>>(mut cards: Vec<C>) -> Vec<C> {
    let mut seen = std::collections::HashSet::new();
    cards.retain(|card| seen.insert(card.borrow().url.clone()));
    cards.sort_by_key(|card| card.borrow().video.is_none());
    cards
}

async fn card(
    vault: &Arc<Vault>,
    found: &FoundVideos,
    mut asked: Asked,
) -> Result<LinkCard, Missed> {
    asked.url = asked.url.trim().to_string();
    asked.title = tidy(&asked.title, MAX_TITLE);
    asked.note = tidy(&asked.note, MAX_NOTE);
    let made = match videos::video_at(&asked.url) {
        Some(video) => video_card(vault, found, &asked, video).await,
        None => page_card(vault, &asked).await,
    };
    made.map_err(|why| Missed { url: asked.url, why })
}

/// Words for a card: one line, nothing in it nobody can see, and no longer
/// than there is room for.
fn tidy(text: &str, max: usize) -> String {
    one_line_ellipsized(&jatayu_core::hidden::strip_hidden(text), max)
}

// ---- a video ------------------------------------------------------------------

/// What YouTube said about a video.
#[derive(Debug, PartialEq, Eq)]
enum Asking {
    /// It is there and may be played outside YouTube.
    Plays(VideoDetails),
    /// It is there, and its owner lets it be watched only on YouTube.
    OnlyThere,
    /// There is no such video.
    Missing,
    /// YouTube did not say.
    Unknown,
}

impl Asking {
    fn read(status: u16, body: &str) -> Self {
        match status {
            200 => videos::parse_details(body).map_or(Self::Unknown, Self::Plays),
            // The answer for a video with playing elsewhere switched off. Not
            // 403, which is also what a refusal of *us* looks like: a network
            // that is kept out, or too many questions.
            401 => Self::OnlyThere,
            // A malformed id is "bad request" and one nobody has is "not
            // found". The id's shape was checked, so both mean the same.
            400 | 404 => Self::Missing,
            _ => Self::Unknown,
        }
    }
}

async fn ask_about(id: &str) -> Asking {
    let asking = async {
        let response = http::client().ok()?.get(videos::details_url(id)).send().await.ok()?;
        let status = response.status().as_u16();
        let body = http::read_capped(response, 256 * 1024, || "too long".into()).await.ok()?;
        Some(Asking::read(status, &String::from_utf8_lossy(&body)))
    };
    tokio::time::timeout(PAGE_TIMEOUT, asking).await.ok().flatten().unwrap_or(Asking::Unknown)
}

/// What the video `id` is: from the vault, when it was asked about before,
/// and otherwise from YouTube, and then kept. `listed` is what a search said
/// of it, which is all that is known when YouTube does not answer.
async fn video(
    vault: &Arc<Vault>,
    id: &str,
    listed: Option<VideoResult>,
) -> CommandResult<KnownVideo> {
    let (held, wanted) = (vault.clone(), id.to_string());
    let known = blocking(move || Ok(held.video_book()?.find(&wanted).cloned())).await?;
    if let Some(mut known) = known {
        known.seconds = known.seconds.or(listed.and_then(|l| l.seconds));
        return Ok(known);
    }
    let (said, picture) = futures::join!(ask_about(id), picture_of(vault, videos::pictures(id)));
    // Not a guess, and not half an answer: what is kept is never asked for
    // again, and every video has a picture.
    let sure = match said {
        Asking::Plays(_) => picture.is_some(),
        Asking::OnlyThere => true,
        Asking::Missing | Asking::Unknown => false,
    };
    let known = judged(id, listed, said, picture)?;
    if sure {
        let (vault, kept) = (vault.clone(), known.clone());
        if let Err(e) = blocking(move || Ok(vault.remember_video(kept)?)).await {
            tracing::warn!(error = %e.message, "could not keep what a video is");
        }
    }
    Ok(known)
}

/// A video, from what was found out about it.
fn judged(
    id: &str,
    listed: Option<VideoResult>,
    said: Asking,
    picture: Option<BlobId>,
) -> CommandResult<KnownVideo> {
    let (details, plays) = match said {
        Asking::Missing => {
            return Err(CommandError::new(codes::NOT_FOUND, "YouTube has no such video."));
        }
        Asking::Plays(details) => (Some(details), true),
        Asking::OnlyThere => (None, false),
        // YouTube is down or slow, not wrong: a video the search found, or
        // one with a picture, is there. One nobody can vouch for is not shown.
        Asking::Unknown if listed.is_some() || picture.is_some() => (None, true),
        Asking::Unknown => {
            return Err(CommandError::new(codes::NETWORK, "YouTube did not answer about it."));
        }
    };
    let seconds = listed.as_ref().and_then(|l| l.seconds);
    let (title, by) = details
        .map(|d| (d.title, d.channel))
        .or(listed.map(|l| (l.title, l.channel)))
        .unwrap_or_default();
    Ok(KnownVideo {
        id: id.into(),
        title: tidy(&title, MAX_TITLE),
        by: tidy(&by, MAX_TITLE),
        seconds,
        plays,
        picture,
    })
}

/// The card for a video. Its own name comes before the assistant's: it is
/// what they will see when it plays.
fn card_of(known: KnownVideo, start: Option<u32>, title: &str, note: &str) -> LinkCard {
    let title = [known.title.as_str(), title, "A video on YouTube"]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_default()
        .to_string();
    LinkCard {
        url: videos::watch_url(&known.id, start),
        title,
        site: "YouTube".into(),
        by: known.by,
        note: note.into(),
        price: None,
        picture: known.picture,
        video: known.plays.then(|| LinkVideo {
            provider: videos::YOUTUBE.into(),
            id: known.id,
            seconds: known.seconds,
            start,
        }),
    }
}

async fn video_card(
    vault: &Arc<Vault>,
    found: &FoundVideos,
    asked: &Asked,
    at: VideoAddress,
) -> Result<LinkCard, String> {
    let listed = found.lock().unwrap().get(&at.id).cloned();
    let known = video(vault, &at.id, listed).await.map_err(|e| e.message)?;
    Ok(card_of(known, at.start, &asked.title, &asked.note))
}

/// The card for a video somebody linked to themselves, in a note or a task:
/// the `video_card` command. With no player when its owner keeps it on
/// YouTube, and "not found" when there is no such video.
pub(crate) async fn linked_video(vault: &Arc<Vault>, address: &str) -> CommandResult<LinkCard> {
    let at = videos::video_at(address)
        .ok_or_else(|| CommandError::new(codes::INVALID, "That is not a video’s address."))?;
    Ok(card_of(video(vault, &at.id, None).await?, at.start, "", ""))
}

/// The card for a video a search found. As [`linked_video`], but one YouTube
/// says nothing about is still there.
pub(crate) async fn found_card(vault: &Arc<Vault>, found: VideoResult) -> CommandResult<LinkCard> {
    let id = found.id.clone();
    Ok(card_of(video(vault, &id, Some(found)).await?, None, "", ""))
}

/// The card for a video that is known already, with nobody asked.
pub(crate) fn kept_card(known: KnownVideo) -> LinkCard {
    card_of(known, None, "", "")
}

// ---- a page -------------------------------------------------------------------

async fn page_card(vault: &Arc<Vault>, asked: &Asked) -> Result<LinkCard, String> {
    // Parsed the way a page to be read is, which refuses what is not a web
    // address and one with a user name in it.
    let url = webpage::parse(&asked.url)?.to_string();
    let site = rules::site_of(&url).ok_or("that is not a web address")?;
    let page = match tokio::time::timeout(PAGE_TIMEOUT, webpage::fetch(&url)).await {
        Ok(Ok(page)) if page.kind == webpage::Kind::Html => {
            let read = move || {
                rules::page_card(&String::from_utf8_lossy(&page.body), page.landed.as_str())
            };
            tokio::task::spawn_blocking(read).await.unwrap_or_default()
        }
        // Something other than markup, which has nothing to say about itself.
        Ok(Ok(_)) => PageCard::default(),
        // A page that is not there, and an address inside somebody's network,
        // are not worth a card.
        Ok(Err(e)) if matches!(e.code.as_str(), codes::NOT_FOUND | codes::FORBIDDEN) => {
            return Err(e.message);
        }
        // Everything else -- a shop that will not answer a program, a slow
        // page, a PDF -- opens well enough in a browser.
        Ok(Err(_)) | Err(_) => PageCard::default(),
    };
    let title = [asked.title.as_str(), &tidy(&page.title, MAX_TITLE), &site]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_default()
        .to_string();
    let picture = match page.picture {
        Some(picture) => picture_of(vault, [picture]).await,
        None => match picture_elsewhere(&title, &url).await {
            Some(picture) => picture_of(vault, [picture]).await,
            None => None,
        },
    };
    Ok(LinkCard {
        url,
        title,
        site,
        by: String::new(),
        note: asked.note.clone(),
        price: page.price,
        picture,
        video: None,
    })
}

/// A picture of the page at `url` from the picture search, for a page that
/// would not give one: some of the largest shops answer a program with an
/// empty page. Only one the search says is on that very page, since the
/// others are pictures of whatever else the words match.
async fn picture_elsewhere(title: &str, url: &str) -> Option<String> {
    let query = picture_query(title, url)?;
    let asking = websearch::search_images(&query, 10);
    let found = tokio::time::timeout(PICTURE_TIMEOUT, asking).await.ok()?.ok()?;
    found.into_iter().find(|p| rules::same_page(&p.page_url, url)).map(|p| p.image_url)
}

/// What to ask the picture search: the title and the site. `None` for a
/// site's front page, which is a picture of nothing in particular.
fn picture_query(title: &str, url: &str) -> Option<String> {
    let parsed = webpage::parse(url).ok()?;
    if parsed.path().trim_matches('/').is_empty() {
        return None;
    }
    Some(format!("{title} {}", rules::site_of(url)?))
}

// ---- its picture ----------------------------------------------------------------

/// The first of `addresses` that is a picture, kept in the vault at a card's
/// size -- fetched and stored on a cover's terms, see
/// [`websearch::fetch_image`]. A card without one is still a card.
async fn picture_of(
    vault: &Arc<Vault>,
    addresses: impl IntoIterator<Item = String>,
) -> Option<BlobId> {
    for address in addresses {
        let fetching = websearch::fetch_image(&address);
        if let Ok(Ok(bytes)) = tokio::time::timeout(PICTURE_TIMEOUT, fetching).await {
            return match covers::store(vault, bytes).await {
                Ok(blob) => Some(blob),
                Err(e) => {
                    tracing::warn!(error = %e, "could not keep a link's picture");
                    None
                }
            };
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_vault() -> (Arc<Vault>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        (Arc::new(jatayu_vault::create(dir.path(), config).unwrap()), dir)
    }

    fn asked() -> Asked {
        Asked {
            url: "https://youtu.be/Q9NqGd7464U?t=30".into(),
            title: "A knot".into(),
            note: "Slow, from the front".into(),
        }
    }

    fn at() -> VideoAddress {
        videos::video_at(&asked().url).unwrap()
    }

    fn listed() -> VideoResult {
        VideoResult {
            id: "Q9NqGd7464U".into(),
            title: "The search's title".into(),
            channel: "The search's channel".into(),
            seconds: Some(78),
            ..Default::default()
        }
    }

    /// The card for the video asked about, from what was found out about it.
    fn made(
        listed: Option<VideoResult>,
        said: Asking,
        picture: Option<BlobId>,
    ) -> CommandResult<LinkCard> {
        let (asked, at) = (asked(), at());
        let known = judged(&at.id, listed, said, picture)?;
        Ok(card_of(known, at.start, &asked.title, &asked.note))
    }

    fn details() -> VideoDetails {
        VideoDetails { title: "How to Tie a Bowline".into(), channel: "NightHawkInLight".into() }
    }

    #[test]
    fn a_video_that_may_be_played_is_a_player_under_its_own_name() {
        let card = made(Some(listed()), Asking::Plays(details()), None).unwrap();
        assert_eq!(card.title, "How to Tie a Bowline");
        assert_eq!((card.site.as_str(), card.by.as_str()), ("YouTube", "NightHawkInLight"));
        assert_eq!(card.url, "https://www.youtube.com/watch?v=Q9NqGd7464U&t=30s");
        assert_eq!(card.note, "Slow, from the front");
        let video = card.video.unwrap();
        assert_eq!((video.provider.as_str(), video.id.as_str()), ("youtube", "Q9NqGd7464U"));
        assert_eq!((video.seconds, video.start), (Some(78), Some(30)));
    }

    #[test]
    fn a_video_its_owner_keeps_on_youtube_is_a_link() {
        let card = made(Some(listed()), Asking::OnlyThere, None).unwrap();
        assert_eq!(card.video, None);
        assert_eq!(card.title, "The search's title");
    }

    #[test]
    fn a_video_that_is_not_there_is_not_shown() {
        assert!(made(None, Asking::Missing, None).is_err());
        assert!(made(None, Asking::Unknown, None).is_err(), "nor one nobody can vouch for");
        let slow = made(Some(listed()), Asking::Unknown, None).unwrap();
        assert!(slow.video.is_some(), "but YouTube being slow does not lose one it listed");
    }

    #[test]
    fn what_youtube_answers_about_a_video_is_told_apart() {
        let there = r#"{"title":"How to Tie a Bowline","author_name":"NightHawkInLight"}"#;
        assert_eq!(Asking::read(200, there), Asking::Plays(details()));
        assert_eq!(Asking::read(200, "<html>"), Asking::Unknown);
        assert_eq!(Asking::read(401, "Unauthorized"), Asking::OnlyThere);
        assert_eq!(Asking::read(403, ""), Asking::Unknown, "it may be us it will not answer");
        assert_eq!(Asking::read(404, "Not Found"), Asking::Missing);
        assert_eq!(Asking::read(503, ""), Asking::Unknown);
    }

    #[test]
    fn the_model_is_told_what_is_on_screen_and_not_what_a_card_is_made_of() {
        let picture = BlobId::of(b"a picture");
        let video = made(Some(listed()), Asking::Plays(details()), Some(picture)).unwrap();
        let shown = Shown {
            links: vec![video.clone()],
            missed: vec![Missed { url: "https://example.com/gone".into(), why: "gone".into() }],
        };
        let result = serde_json::to_value(&shown).unwrap();
        assert_eq!(cards_of(SHOW_LINKS, &result), vec![video]);
        assert!(cards_of("web_search", &result).is_empty());
        assert_eq!(shown_line(SHOW_LINKS, &result), "1 video");

        let told = for_model(&result, false);
        assert!(told["note"].as_str().unwrap().contains("on their screen"));
        let talked = for_model(&result, true);
        assert!(!talked["note"].as_str().unwrap().contains("on their screen"));
        assert_eq!(told["shown"][0]["title"], "How to Tie a Bowline");
        assert_eq!(told["shown"][0]["length"], "1:18");
        assert_eq!(told["shown"][0]["plays_here"], true);
        assert_eq!(told["not_shown"][0]["url"], "https://example.com/gone");
        assert!(!told.to_string().contains(&picture.to_string()));
    }

    #[test]
    fn the_line_counts_videos_and_links_apart() {
        let link = json!({ "url": "https://example.com/a", "title": "A", "site": "example.com" });
        let mut video = link.clone();
        video["video"] = json!({ "provider": "youtube", "id": "Q9NqGd7464U" });
        let line = |links: Value| shown_line(SHOW_LINKS, &json!({ "links": links }));
        assert_eq!(line(json!([link])), "1 link");
        assert_eq!(line(json!([video, video, link])), "2 videos and 1 link");
        assert_eq!(line(json!([])), "");
        assert_eq!(shown_line(SHOW_LINKS, &json!("nonsense")), "");
    }

    #[test]
    fn a_front_page_has_no_picture_looked_up_for_it() {
        assert_eq!(picture_query("Lodge", "https://www.lodgecastiron.com/"), None);
        assert_eq!(
            picture_query("Lodge skillet", "https://www.lodgecastiron.com/products/skillet"),
            Some("Lodge skillet lodgecastiron.com".into())
        );
    }

    #[test]
    fn a_title_is_one_line_with_nothing_hidden_in_it() {
        assert_eq!(tidy("A\u{202e} pan\n for  eggs", 40), "A pan for eggs");
        assert_eq!(tidy(&"long ".repeat(100), 20).chars().count(), 21);
    }

    /// Nothing here reaches the network either: what the vault knows of a
    /// video is what is answered, in a note as in a conversation.
    #[tokio::test]
    async fn a_video_asked_about_before_is_not_asked_about_again() {
        let (vault, _dir) = test_vault();
        let known = KnownVideo {
            id: at().id,
            title: "How to Tie a Bowline".into(),
            by: "NightHawkInLight".into(),
            seconds: Some(78),
            plays: true,
            picture: None,
        };
        vault.remember_video(known.clone()).unwrap();
        let card = linked_video(&vault, &asked().url).await.unwrap();
        assert_eq!((card.title.as_str(), card.by.as_str()), (&*known.title, &*known.by));
        assert_eq!(card.note, "", "the words beside it are the person's own");
        let video = card.video.unwrap();
        assert_eq!((video.seconds, video.start), (Some(78), Some(30)));
        let shown = show(&vault, &FoundVideos::default(), vec![asked()]).await;
        assert_eq!(shown.links[0].title, "How to Tie a Bowline");

        let elsewhere = linked_video(&vault, "https://example.com/watch?v=Q9NqGd7464U").await;
        assert_eq!(elsewhere.unwrap_err().code, codes::INVALID);
    }

    /// Nothing here reaches the network: a private address is refused before
    /// a request is made, and the rest are not addresses.
    #[tokio::test]
    async fn an_address_that_should_not_be_fetched_is_said_and_not_shown() {
        let (vault, _dir) = test_vault();
        let asked = |url: &str| Asked { url: url.into(), title: "x".into(), ..Default::default() };
        let shown = show(
            &vault,
            &FoundVideos::default(),
            vec![
                asked("http://192.168.1.1/admin"),
                asked("http://192.168.1.1/admin"),
                asked("javascript:alert(1)"),
                asked("https://bank.example@evil.example/"),
            ],
        )
        .await;
        assert!(shown.links.is_empty(), "{shown:?}");
        assert_eq!(shown.missed.len(), 3, "and the same one twice is one");
        assert!(nothing_to_show(&shown.missed).contains("private network"));
    }

    /// `cargo test -p jatayu-service --lib links::tests::live -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks YouTube and three shops"]
    async fn live_cards() {
        let (vault, _dir) = test_vault();
        let (found, note) =
            websearch::search_videos(&vault, "how to tie a bowline", 3).await.unwrap();
        println!("note: {note:?}");
        println!("{found:#?}");
        let videos: FoundVideos = Default::default();
        videos.lock().unwrap().extend(found.iter().map(|v| (v.id.clone(), v.clone())));
        let mut wanted = vec![Asked { url: found[0].url.clone(), ..Default::default() }];
        for (title, url) in [
            ("Instant Pot Duo 7-in-1", "https://www.amazon.com/dp/B00FLYWNYQ"),
            (
                "TÄRNABY table lamp",
                "https://www.ikea.com/us/en/p/taernaby-table-lamp-anthracite-10323889/",
            ),
            ("No such video", "https://www.youtube.com/watch?v=AAAAAAAAAAA"),
        ] {
            wanted.push(Asked { url: url.into(), title: title.into(), ..Default::default() });
        }
        let shown = show(&vault, &videos, wanted).await;
        println!("{shown:#?}");
        println!("{:#}", for_model(&serde_json::to_value(&shown).unwrap(), false));
    }
}
