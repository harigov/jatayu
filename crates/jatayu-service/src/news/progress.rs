//! What somebody is partway through, wherever it lives: an episode or an
//! article in the Feed, a recording or a document in Files, a book on a
//! shelf. See `docs/plans/feed-in-progress.md`.
//!
//! Three places know how far somebody got, and this reads all three into one
//! list, most recently touched first:
//!
//! - the Feed's record of what was read and heard ([`Consumption`]), for
//!   stories, files played or read, and library items read through the
//!   Feed or the reader -- partway by [`Consumption::in_progress`];
//! - a document's place in the reader, which `save_reader_position` now also
//!   keeps as a [`Consumption`] of the file (or of the library item the file
//!   belongs to), so it arrives by the first road;
//! - a library item marked as being read, watched or played now
//!   ([`ItemStatus::Active`]) that has no record in the Feed -- a paper book
//!   counted in pages by hand, a series watched elsewhere.
//!
//! A connection that may not see Files is shown no files, and one that may
//! not see the Library no items: the command is the Feed's, and what it lists
//! from elsewhere is only listed to whoever could read it there.
//!
//! [`ItemStatus::Active`]: jatayu_core::library::ItemStatus::Active

use crate::ctx::{Ctx, Scope};
use crate::error::CommandResult;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::id::{ItemId, KindId, StoryId};
use jatayu_core::library::{Item, ItemStatus, Progress};
use jatayu_core::news::listening::IN_PROGRESS_DAYS;
use jatayu_core::news::{ConsumeMode, ConsumedQuery, Consumption, ContentRef, Story};
use jatayu_core::store::library::ItemQuery;
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The most the list holds.
pub const MAX_LIMIT: u32 = 200;
/// What it holds when the caller does not say.
pub const DEFAULT_LIMIT: u32 = 100;

/// One thing somebody is partway through.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InProgress {
    pub what: ContentRef,
    pub title: String,
    /// The show, the feed, the shelf, or the folder in Files.
    pub source: String,
    pub mode: ConsumeMode,
    /// When it was last read, heard or watched -- or, for an item with no
    /// record, last changed on its shelf.
    pub last_at: Timestamp,
    /// How far, from 0 to 1; 0 when that cannot be told.
    pub progress: f32,
    /// The Feed's record of how far, for all but an item kept only on its
    /// shelf: where to pick up from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption: Option<Consumption>,
    /// The story, while the Feed still has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<Story>,
    /// A library item's own progress, in its own unit: "page 120 of 300",
    /// "episode 4".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_progress: Option<Progress>,
}

/// How many records of what is unfinished are looked through: the newest,
/// of which only those started and not put down are kept.
const SCAN: u32 = 500;

/// Everything partway through that `ctx` may see, most recently touched
/// first, at most `limit` (0 is [`DEFAULT_LIMIT`]; never more than
/// [`MAX_LIMIT`]).
pub async fn in_progress(
    svc: &Arc<Service>,
    ctx: &Ctx,
    limit: u32,
) -> CommandResult<Vec<InProgress>> {
    let vault = svc.require()?;
    let now = svc.now();
    let library = ctx.holds(Scope::Library);
    let ctx = ctx.clone();
    let limit = match limit {
        0 => DEFAULT_LIMIT,
        n => n.min(MAX_LIMIT),
    } as usize;
    blocking(move || {
        let mut list = gather(&vault, &ctx, library, now)?;
        list.sort_by_key(|a| std::cmp::Reverse(a.last_at));
        list.truncate(limit);
        Ok(list)
    })
    .await
}

/// The entries from all three places, in no order.
fn gather(
    vault: &Vault,
    ctx: &Ctx,
    library: bool,
    now: Timestamp,
) -> CommandResult<Vec<InProgress>> {
    let since = now - SignedDuration::from_hours(24 * IN_PROGRESS_DAYS);
    let query = ConsumedQuery {
        unfinished_only: true,
        since: Some(since),
        limit: SCAN,
        ..ConsumedQuery::default()
    };
    let records: Vec<Consumption> =
        vault.consumptions(&query)?.into_iter().filter(|c| c.in_progress(now)).collect();

    let story_ids: Vec<StoryId> = records
        .iter()
        .filter_map(|c| match c.what {
            ContentRef::Story(id) => Some(id),
            _ => None,
        })
        .collect();
    let mut stories: HashMap<StoryId, Story> = if story_ids.is_empty() {
        HashMap::new()
    } else {
        vault.stories_by_id(&story_ids)?.into_iter().map(|s| (s.id, s)).collect()
    };
    let shelves: HashMap<KindId, String> = if library {
        vault.kinds()?.into_iter().map(|k| (k.id, k.name)).collect()
    } else {
        HashMap::new()
    };

    let mut list = Vec::new();
    let mut listed: HashSet<ItemId> = HashSet::new();
    for c in records {
        let mut entry = from_record(&c);
        match c.what {
            // A story the Feed no longer has cannot be picked up again: its
            // source was unfollowed, or it aged out unread to the end.
            ContentRef::Story(id) => match stories.remove(&id) {
                Some(story) => entry.story = Some(story),
                None => continue,
            },
            ContentRef::File(_) => {
                // A file somebody may not see is not theirs to be told of, nor
                // is one that is gone.
                if !may_see(ctx, vault, &c.what) {
                    continue;
                }
            }
            ContentRef::Item(id) => {
                let item = match vault.item(id) {
                    Ok(item) if library => item,
                    _ => continue,
                };
                if matches!(item.status, ItemStatus::Done | ItemStatus::Abandoned) {
                    continue;
                }
                if entry.source.is_empty() {
                    entry.source = shelves.get(&item.kind_id).cloned().unwrap_or_default();
                }
                entry.item_progress = item.progress.clone();
                listed.insert(id);
            }
        }
        list.push(entry);
    }

    if library {
        let active = ItemQuery { statuses: vec![ItemStatus::Active], ..ItemQuery::default() };
        for item in vault.items(&active)? {
            if listed.contains(&item.id) {
                continue;
            }
            // Marked finished in the Feed while the shelf still says it is
            // being got through: the record is the later word, and the scan
            // above, which keeps only the unfinished, never saw it.
            let finished = vault
                .consumption(&ContentRef::Item(item.id))
                .ok()
                .flatten()
                .is_some_and(|c| c.finished);
            if finished {
                continue;
            }
            let source = shelves.get(&item.kind_id).cloned().unwrap_or_default();
            let unit = vault.kind(item.kind_id).map(|k| k.progress_unit).unwrap_or_default();
            list.push(from_item(item, source, &unit));
        }
    }
    Ok(list)
}

/// Whether `ctx` may be told of the record of `what`: a story always, as the
/// Feed's own; a file only by a connection that holds Files and may see the
/// file's origin (a file that is gone is nobody's); a library item only by
/// one that holds the Library. The Feed's record names what was read, so it
/// is no way round the scope of where the thing lives.
pub(crate) fn may_see(ctx: &Ctx, vault: &Vault, what: &ContentRef) -> bool {
    match what {
        ContentRef::Story(_) => true,
        ContentRef::File(id) => {
            ctx.holds(Scope::Files)
                && vault
                    .file(*id)
                    .is_ok_and(|file| crate::domains::files::sees_origin(ctx, file.origin))
        }
        ContentRef::Item(_) => ctx.holds(Scope::Library),
    }
}

/// An entry from the Feed's own record.
fn from_record(c: &Consumption) -> InProgress {
    let mut progress = c.progress;
    if progress <= 0.0 {
        let timed = match (c.position_ms, c.duration_ms) {
            (Some(at), Some(of)) if of > 0 => Some(at as f32 / of as f32),
            _ => None,
        };
        let paged = match (c.page, c.pages) {
            (Some(at), Some(of)) if of > 0 => Some(at as f32 / of as f32),
            _ => None,
        };
        progress = timed.or(paged).unwrap_or(0.0);
    }
    InProgress {
        what: c.what,
        title: c.title.clone(),
        source: c.source.clone(),
        mode: c.mode,
        last_at: c.last_at,
        progress: progress.clamp(0.0, 1.0),
        consumption: Some(c.clone()),
        story: None,
        item_progress: None,
    }
}

/// An entry for an item that is being got through and has no record in the
/// Feed: its own progress, and a guess at how it is taken in from the unit
/// its shelf counts in.
fn from_item(item: Item, source: String, unit: &str) -> InProgress {
    let unit = item.progress.as_ref().map_or(unit, |p| p.unit.as_str()).to_ascii_lowercase();
    let mode = match unit.as_str() {
        "episode" | "episodes" | "minute" | "minutes" => ConsumeMode::Watch,
        _ => ConsumeMode::Read,
    };
    InProgress {
        what: ContentRef::Item(item.id),
        title: item.title,
        source,
        mode,
        last_at: item.updated_at,
        progress: item.progress.as_ref().and_then(Progress::fraction).unwrap_or(0.0),
        consumption: None,
        story: None,
        item_progress: item.progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::Caller;
    use jatayu_core::files::{FileOrigin, ImportOptions};
    use jatayu_core::id::FileId;
    use jatayu_core::news::Span;

    fn world() -> (Arc<Service>, Arc<Vault>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let svc = Arc::new(Service::new());
        let vault = svc.set(vault);
        (svc, vault, dir)
    }

    fn holding(scopes: Vec<Scope>) -> Ctx {
        Ctx {
            caller: Caller::Socket,
            scopes,
            proved_at: None,
            request_id: None,
            window: None,
            user: None,
            device_name: None,
        }
    }

    /// A story in the Feed, under a show of its own.
    fn episode(vault: &Vault) -> StoryId {
        use jatayu_core::news::{NewsSource, SourceKind};
        let source = NewsSource::new(
            SourceKind::Web { url: format!("https://example.com/{}.xml", StoryId::new()) },
            "A show",
        );
        vault.save_news_source(&source).unwrap();
        let key = vault.news_key(&format!("{}/episode", source.id)).unwrap();
        let story = Story::new(source.id, key, "Episode", Timestamp::now());
        vault.insert_stories(&[(story.clone(), None)]).unwrap();
        story.id
    }

    fn heard(ms: u64, ago_minutes: i64) -> Consumption {
        heard_of(StoryId::new(), ms, ago_minutes)
    }

    fn heard_of(story: StoryId, ms: u64, ago_minutes: i64) -> Consumption {
        let what = ContentRef::Story(story);
        let mut c = Consumption::new(what, "Episode", ConsumeMode::Listen);
        c.last_at = Timestamp::now() - SignedDuration::from_mins(ago_minutes);
        c.heard = vec![Span { start_ms: 0, end_ms: ms }];
        c.duration_ms = Some(600_000);
        c.progress = ms as f32 / 600_000.0;
        c
    }

    fn ids(list: &[InProgress]) -> Vec<ContentRef> {
        list.iter().map(|e| e.what).collect()
    }

    #[tokio::test]
    async fn only_what_was_started_and_not_finished_is_listed_most_recent_first() {
        let (svc, vault, _dir) = world();
        let old = heard_of(episode(&vault), 30_000, 120);
        let recent = heard_of(episode(&vault), 60_000, 5);
        let glanced = heard_of(episode(&vault), 5_000, 1);
        let mut finished = heard_of(episode(&vault), 30_000, 2);
        finished.finished = true;
        let gone = heard(30_000, 3);
        for c in [&old, &recent, &glanced, &finished, &gone] {
            vault.save_consumption(c).unwrap();
        }
        let list = in_progress(&svc, &Ctx::local(), 0).await.unwrap();
        assert_eq!(
            ids(&list),
            vec![recent.what, old.what],
            "a glance, a finish and a story the Feed no longer has are left out"
        );
        assert_eq!(list[0].consumption.as_ref(), Some(&recent));
        assert!(list[0].story.is_some());
        assert!((list[0].progress - recent.progress).abs() < 1e-6);

        let one = in_progress(&svc, &Ctx::local(), 1).await.unwrap();
        assert_eq!(ids(&one), vec![recent.what]);
    }

    #[tokio::test]
    async fn a_document_is_listed_only_to_a_connection_that_holds_files() {
        let (svc, vault, dir) = world();
        let folder = tempfile::tempdir().unwrap();
        vault.set_up_files_folder(Some(folder.path())).unwrap();
        let file = vault
            .import_bytes(b"words", "paper.txt", &ImportOptions::new(FileOrigin::Files))
            .unwrap();
        let mut read = Consumption::new(ContentRef::File(file.id), "paper", ConsumeMode::Read);
        read.page = Some(3);
        read.pages = Some(10);
        vault.save_consumption(&read).unwrap();
        let mut gone = Consumption::new(ContentRef::File(FileId::new()), "gone", ConsumeMode::Read);
        gone.page = Some(3);
        vault.save_consumption(&gone).unwrap();

        let all = in_progress(&svc, &Ctx::local(), 0).await.unwrap();
        assert_eq!(ids(&all), vec![read.what]);
        assert!((all[0].progress - 0.3).abs() < 1e-6, "page over pages when no progress is kept");
        let news = in_progress(&svc, &holding(vec![Scope::News]), 0).await.unwrap();
        assert!(news.is_empty());
        let files = in_progress(&svc, &holding(vec![Scope::Files]), 0).await.unwrap();
        assert_eq!(ids(&files), vec![read.what]);
        drop(dir);
    }

    #[tokio::test]
    async fn an_active_item_with_no_record_is_listed_from_its_shelf_with_its_own_progress() {
        let (svc, vault, _dir) = world();
        vault.seed_library().unwrap();
        let kinds = vault.kinds().unwrap();
        let pages = kinds.iter().find(|k| k.progress_unit.eq_ignore_ascii_case("page")).unwrap();
        let mut book = Item::new(pages.id, "Dune");
        book.status = ItemStatus::Active;
        book.progress = Some(Progress::new(120, Some(300), "page"));
        let mut wished = Item::new(pages.id, "Later");
        wished.progress = Some(Progress::new(1, Some(300), "page"));
        let mut recorded = Item::new(pages.id, "Recorded");
        recorded.status = ItemStatus::Active;
        for item in [&book, &wished, &recorded] {
            vault.save_item(item).unwrap();
        }
        let what = ContentRef::Item(recorded.id);
        let mut record = Consumption::new(what, "Recorded", ConsumeMode::Read);
        record.page = Some(4);
        record.progress = 0.4;
        vault.save_consumption(&record).unwrap();

        let list = in_progress(&svc, &Ctx::local(), 0).await.unwrap();
        let entry = list.iter().find(|e| e.what == ContentRef::Item(book.id)).unwrap();
        assert_eq!(entry.title, "Dune");
        assert_eq!(entry.source, pages.name);
        assert_eq!(entry.item_progress, book.progress);
        assert!((entry.progress - 0.4).abs() < 1e-6);
        assert_eq!(entry.mode, ConsumeMode::Read);
        assert!(entry.consumption.is_none());
        assert!(list.iter().all(|e| e.what != ContentRef::Item(wished.id)), "not Active");
        let recorded = list.iter().find(|e| e.what == ContentRef::Item(recorded.id)).unwrap();
        assert!(recorded.consumption.is_some(), "listed by its record, once");
        assert_eq!(list.len(), 2);

        // Not shown to a connection that cannot read the Library.
        let news = in_progress(&svc, &holding(vec![Scope::News]), 0).await.unwrap();
        assert!(news.is_empty());
    }

    #[tokio::test]
    async fn an_active_item_marked_finished_stays_off_the_list() {
        let (svc, vault, _dir) = world();
        vault.seed_library().unwrap();
        let kind = vault.kinds().unwrap().remove(0);
        let mut book = Item::new(kind.id, "Done in the Feed");
        book.status = ItemStatus::Active;
        let mut stale = Item::new(kind.id, "Stale record");
        stale.status = ItemStatus::Active;
        vault.save_item(&book).unwrap();
        vault.save_item(&stale).unwrap();
        let mut finished = Consumption::new(ContentRef::Item(book.id), "Done", ConsumeMode::Read);
        finished.finished = true;
        vault.save_consumption(&finished).unwrap();
        let mut old = Consumption::new(ContentRef::Item(stale.id), "Stale", ConsumeMode::Read);
        old.last_at = Timestamp::now() - SignedDuration::from_hours(24 * 400);
        vault.save_consumption(&old).unwrap();

        let list = in_progress(&svc, &Ctx::local(), 0).await.unwrap();
        assert_eq!(ids(&list), vec![ContentRef::Item(stale.id)], "the shelf still says it is read");
    }

    #[test]
    fn a_record_is_seen_only_by_a_connection_that_may_see_what_it_is_of() {
        let (_svc, vault, _dir) = world();
        let folder = tempfile::tempdir().unwrap();
        vault.set_up_files_folder(Some(folder.path())).unwrap();
        let file = vault
            .import_bytes(b"words", "divorce.txt", &ImportOptions::new(FileOrigin::Files))
            .unwrap();
        let story = ContentRef::Story(StoryId::new());
        let (file, item) = (ContentRef::File(file.id), ContentRef::Item(ItemId::new()));
        let news = holding(vec![Scope::News]);
        assert!(may_see(&news, &vault, &story));
        assert!(!may_see(&news, &vault, &file));
        assert!(!may_see(&news, &vault, &item));
        assert!(may_see(&holding(vec![Scope::News, Scope::Files]), &vault, &file));
        assert!(may_see(&holding(vec![Scope::News, Scope::Library]), &vault, &item));
        assert!(may_see(&Ctx::local(), &vault, &file));
        let gone = ContentRef::File(FileId::new());
        assert!(!may_see(&Ctx::local(), &vault, &gone));
    }
}
