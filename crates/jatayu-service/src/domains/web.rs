//! Searching the web, and bringing a picture home.
//!
//! Its own scope and its own module rather than a corner of the library,
//! because it is a facility and not a feature of one app: anything may call
//! `web_search`. It is also the one capability that puts a request on the
//! network, which is why a client can be issued a token that reaches a shelf
//! and not this.

use crate::command;
use crate::covers;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::links;
use crate::service::{Service, blocking};
use crate::websearch;
use jatayu_core::ItemId;
use jatayu_core::KindId;
use jatayu_core::activity::SecurityEvent;
use jatayu_core::agent::LinkCard;
use jatayu_core::library::Item;
use jatayu_core::websearch::engine::{Engine, WebSearchChange, WebSearchInfo};
use jatayu_core::websearch::images::{DEFAULT_IMAGES, ImageResult};
use jatayu_core::websearch::{SearchRequest, SearchResult, Source};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::Nothing;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: String,
    pub label: String,
    pub has_images: bool,
}

impl SourceInfo {
    fn of(source: Source) -> Self {
        Self {
            id: source.slug().to_string(),
            label: source.label().to_string(),
            has_images: source.has_images(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    pub request: SearchRequest,
}

/// A change to which engine searches the web, or to a key: to keep, or to
/// try. What is left out is left alone; an empty key is one to forget.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeWebSearch {
    #[serde(default)]
    pub engine: Option<Engine>,
    #[serde(default)]
    pub brave_key: Option<String>,
    #[serde(default)]
    pub exa_key: Option<String>,
}

impl From<ChangeWebSearch> for WebSearchChange {
    fn from(args: ChangeWebSearch) -> Self {
        Self { engine: args.engine, brave_key: args.brave_key, exa_key: args.exa_key }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    pub kind_id: KindId,
    pub query: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Apply {
    pub id: ItemId,
    pub result: SearchResult,
    pub overwrite: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchImage {
    pub url: String,
}

/// A video's address, in any shape YouTube hands out.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoCard {
    pub url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageSearch {
    pub query: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Search the web. The general entry point; any part of the app may call it.
///
/// Takes a whole [`SearchRequest`] rather than a bare string so that the choice
/// of source, the kind hint and the limit are the caller's, and so that adding
/// a source later is not a new command.
async fn web_search(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Search,
) -> CommandResult<Vec<SearchResult>> {
    // A locked vault is not a technical obstacle to a search -- nothing here
    // touches storage -- but it is the wrong moment for one. The lock screen
    // must not be a place from which requests leave the machine.
    let vault = svc.require_unlocked()?;
    websearch::search(&vault, &args.request).await
}

/// Which engine searches the web, and whether each key is set. Never a key.
async fn web_search_info(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<WebSearchInfo> {
    svc.on_vault(|vault| vault.web_search_info()).await
}

/// Choose the engine, or store or forget a key. What is left out stays as it
/// is, and a key is never answered.
async fn save_web_search(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ChangeWebSearch,
) -> CommandResult<WebSearchInfo> {
    let change = WebSearchChange::from(args);
    let (info, changed) = svc
        .on_vault(move |vault| {
            let before = vault.web_search_info()?;
            let info = vault.change_web_search(&change)?;
            // A key typed again may end as the last one did, so it counts
            // whatever the hints say.
            let typed = [&change.brave_key, &change.exa_key]
                .into_iter()
                .any(|key| key.as_deref().is_some_and(|key| !key.trim().is_empty()));
            let changed = typed || info != before;
            Ok((info, changed))
        })
        .await?;
    if changed {
        crate::activity::note_security(
            &svc,
            &ctx,
            SecurityEvent::ConnectionChanged,
            "Web search",
            true,
        );
    }
    Ok(info)
}

/// Make one search as `save_web_search` would leave things, with no other
/// engine to fall back on, and answer how many results came back. Nothing is
/// kept: a key just pasted is known to work, or why it does not, before it
/// takes the place of one that did.
async fn check_web_search(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ChangeWebSearch,
) -> CommandResult<usize> {
    let vault = svc.require_unlocked()?;
    websearch::check(&vault, &args.into()).await
}

/// The sources a search can be run against, for the picker.
async fn search_sources(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<SourceInfo>> {
    Ok(Source::ALL.iter().map(|s| SourceInfo::of(*s)).collect())
}

/// Look a title up using whatever source a shelf prefers, falling back to a
/// plain web search when that source draws a blank.
async fn lookup_metadata(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Lookup,
) -> CommandResult<Vec<SearchResult>> {
    let vault = svc.require_unlocked()?;
    let kind_id = args.kind_id;
    let kind = {
        let vault = vault.clone();
        blocking(move || Ok(vault.kind(kind_id)?)).await?
    };
    let limit = args.limit.unwrap_or(websearch::DEFAULT_LIMIT);
    Ok(websearch::lookup(&vault, args.query.trim(), &kind, limit).await?.hits)
}

/// Apply a chosen result to an item, downloading its cover on the way.
///
/// `overwrite` is the "yes, replace what is there" offered on an explicit
/// re-fetch. Even then it leaves notes, your rating and the status alone -- see
/// `jatayu_core::websearch::apply`, which is where that rule lives and is
/// tested.
async fn apply_metadata(svc: Arc<Service>, _ctx: Ctx, args: Apply) -> CommandResult<Item> {
    let vault = svc.require_unlocked()?;
    let id = args.id;
    let (mut item, kind) = {
        let vault = vault.clone();
        blocking(move || {
            let item = vault.item(id)?;
            let kind = vault.kind(item.kind_id)?;
            Ok((item, kind))
        })
        .await?
    };
    websearch::apply_and_cover(&vault, &args.result, &kind, &mut item, args.overwrite).await;

    let saved = item.clone();
    let vault = vault.clone();
    blocking(move || Ok(vault.save_item(&saved)?)).await?;
    Ok(item)
}

/// Download a picture into the vault as a cover and return its content
/// address.
///
/// It comes back as a blob id the `jatayu://` protocol will serve. Nothing
/// in the interface ever loads a remote image directly -- see `websearch.rs`
/// for why, and the content security policy for the check that outlives the
/// reason. What is kept is made a cover's size first (`covers::store`), since
/// a cover is all anything asks this for: a caller that one day wants a
/// picture at full size wants a command of its own.
async fn fetch_image(svc: Arc<Service>, _ctx: Ctx, args: FetchImage) -> CommandResult<String> {
    // Checked *before* the fetch, like `web_search`, and not left to the blob
    // store to refuse afterwards. Without this a locked vault still put a
    // request on the wire and only failed once the answer came back, which is
    // precisely the thing the rule exists to prevent.
    let vault = svc.require_unlocked()?;
    let bytes = websearch::fetch_image(&args.url).await?;
    Ok(covers::store(&vault, bytes).await?.to_hex())
}

/// The card for a video somebody linked to: its name, who made it and its
/// picture. Asked of YouTube the first time and kept, so drawing the same
/// note again asks nobody. "Not found" when there is no such video.
async fn video_card(svc: Arc<Service>, _ctx: Ctx, args: VideoCard) -> CommandResult<LinkCard> {
    let vault = svc.require_unlocked()?;
    links::linked_video(&vault, &args.url).await
}

/// Look for pictures of something: Bing, and Wikimedia Commons when Bing has
/// nothing. See `jatayu_core::websearch::images` for why those two.
///
/// What comes back are addresses, and nothing is fetched or kept: a grid
/// shows each through `image_preview`, and the one somebody picks comes home
/// through `fetch_image` like any other cover.
async fn image_search(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ImageSearch,
) -> CommandResult<Vec<ImageResult>> {
    // Not from the lock screen, for `web_search`'s reason.
    let _ = svc.require_unlocked()?;
    websearch::search_images(&args.query, args.limit.unwrap_or(DEFAULT_IMAGES)).await
}

/// A picture for a grid, as a `data:` address, fetched on a cover's terms and
/// kept nowhere. See `websearch::preview`.
async fn image_preview(svc: Arc<Service>, _ctx: Ctx, args: FetchImage) -> CommandResult<String> {
    let _ = svc.require_unlocked()?;
    websearch::preview(&args.url).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "web_search", scope: Web, effect: Read,
        args: Search, returns: "SearchResult[]",
        signature: &[("request", "SearchRequest", true)],
        run: web_search,
    },
    // Setting the engine or a key needs the whole vault, not `web` alone: a
    // client narrowed to searching could otherwise put its own key in, and
    // read every search the person makes in that account's history.
    command! {
        name: "web_search_info", scope: Web, effect: Read,
        args: Nothing, returns: "WebSearchInfo", signature: &[],
        run: web_search_info,
    },
    command! {
        name: "save_web_search", scope: All, effect: Write,
        change: Settings / Updated,
        sensitive: true,
        args: ChangeWebSearch, returns: "WebSearchInfo",
        signature: &[
            ("engine", "SearchEngine | null", false),
            ("braveKey", "string | null", false),
            ("exaKey", "string | null", false),
        ],
        run: save_web_search,
    },
    command! {
        name: "check_web_search", scope: Web, effect: Read,
        args: ChangeWebSearch, returns: "number",
        signature: &[
            ("engine", "SearchEngine | null", false),
            ("braveKey", "string | null", false),
            ("exaKey", "string | null", false),
        ],
        run: check_web_search,
    },
    command! {
        name: "search_sources", scope: Web, effect: Read,
        args: Nothing, returns: "SourceInfo[]", signature: &[],
        run: search_sources,
    },
    command! {
        name: "lookup_metadata", scope: Web, effect: Read,
        args: Lookup, returns: "SearchResult[]",
        signature: &[
            ("kindId", "KindId", true),
            ("query", "string", true),
            ("limit", "number | null", false),
        ],
        run: lookup_metadata,
    },
    command! {
        name: "apply_metadata", scope: Web, effect: Write,
        change: Item / Updated,
        id: |a: &Apply| Some(a.id.to_string()),
        args: Apply, returns: "Item",
        signature: &[
            ("id", "ItemId", true),
            ("result", "SearchResult", true),
            ("overwrite", "boolean", true),
        ],
        run: apply_metadata,
    },
    command! {
        name: "fetch_image", scope: Web, effect: Write,
        // Writes a blob. Invisible until an item references it, and the save that
        // does the referencing announces itself.
        unannounced: true,
        args: FetchImage, returns: "string",
        signature: &[("url", "string", true)],
        run: fetch_image,
    },
    command! {
        name: "video_card", scope: Web, effect: Write,
        // Keeps what YouTube said of the video. Whoever asked is answered with
        // it, and nothing else drawn changes.
        unannounced: true,
        args: VideoCard, returns: "LinkCard",
        signature: &[("url", "string", true)],
        run: video_card,
    },
    command! {
        name: "image_search", scope: Web, effect: Read,
        args: ImageSearch, returns: "ImageResult[]",
        signature: &[("query", "string", true), ("limit", "number | null", false)],
        run: image_search,
    },
    command! {
        name: "image_preview", scope: Web, effect: Read,
        args: FetchImage, returns: "string",
        signature: &[("url", "string", true)],
        run: image_preview,
    },
];
