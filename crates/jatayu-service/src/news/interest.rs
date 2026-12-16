//! How much somebody would want each story: "For me". See
//! `docs/plans/feed-in-progress.md`.
//!
//! Three things are blended into one score from -1 to 1
//! ([`blend`]):
//!
//! - the criteria the person wrote or took from a suggestion, answered by the
//!   ranker ([`jatayu_core::news::Rank`]) -- when there are any and this story
//!   has been answered;
//! - the source's [`Affinity`]: what the Feed's record of what was read and
//!   heard says of it -- the episodes finished, the ones started and dropped,
//!   how many of its recent ones were started at all -- and the person's own
//!   lean ("More from this show");
//! - how new it is.
//!
//! # The affinity of a source
//!
//! From the record of the last [`LOOKBACK_DAYS`] days (at most [`RECORDS`]
//! of the most recently touched), per source: `finished` stories, `started`
//! ones (finished, partway through, or started and put down) and `dropped`
//! ones (started, not finished, under half done, untouched for
//! [`DROPPED_AFTER_DAYS`]). The history is
//! `(finished - 0.5 * dropped) / (started + 3)`; the 3 is smoothing, so one
//! episode finished does not make a show a favourite (1 of 1 is 0.25) and
//! ten of ten do (0.77). Below nought it is doubled, since it can never fall
//! below -0.5. The person's lean ("More from this show", 1 or -1) adds
//! `0.5 * lean`, and the sum is clamped to -1..1. A source with no record and
//! no lean is 0.
//!
//! The same score orders Recommended (so it is not newest first when no
//! criteria are written) and a list sorted For me. Every reason it gives is
//! one a person can check: a criterion in their words, or what they did.

use super::rank::{self, Setup};
use crate::error::CommandResult;
use crate::service::{Service, blocking};
use jatayu_core::id::{NewsSourceId, StoryId};
use jatayu_core::news::listening::{READ_STARTED, STARTED_MS};
use jatayu_core::news::{ConsumeMode, ConsumedQuery, Consumption, ContentRef, Story};
use jatayu_core::store::news::StoryQuery;
use jatayu_core::{Result as CoreResult, Vault};
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

/// The most a list sorted For me holds.
pub const MAX_LIMIT: u32 = 200;
/// What it holds when the caller does not say.
pub const DEFAULT_LIMIT: u32 = 100;

/// How far back the record is read for a source's affinity.
const LOOKBACK_DAYS: i64 = 180;
/// The most records read: the store's own page.
const RECORDS: u32 = 500;
/// Left partway this long ago, something has been put down rather than
/// paused.
const DROPPED_AFTER_DAYS: i64 = 14;
/// Less done than this and left, it was dropped; more and it was nearly
/// finished, which is no complaint about the source.
const DROPPED_BELOW: f32 = 0.5;
/// How many stories' worth of nothing a source's history is smoothed with.
const SMOOTHING: f32 = 3.0;
/// How much of the history one dropped story takes away, against one
/// finished adding a whole.
const DROPPED_WEIGHT: f32 = 0.5;
/// How much the person's own lean on a source adds, which is as much as
/// finishing all of a long run of its stories.
const LEAN_WEIGHT: f32 = 0.5;

/// The most reasons one story gives.
pub(super) const MAX_REASONS: usize = 3;
/// A source is one the person finishes when at least this many of its stories
/// were, and at least [`FINISHES_SHARE`] of those started.
const FINISHES_AT_LEAST: u32 = 3;
const FINISHES_SHARE: f32 = 0.6;

/// How many requests to answer the ranker is asked for at once from one list.
pub(super) const MAX_WANTED: usize = 100;

/// What the weights of [`blend`] are, with a rank of the criteria and without.
const WITH_RANK: (f32, f32, f32) = (0.5, 0.35, 0.15);
const WITHOUT_RANK: (f32, f32) = (0.7, 0.3);
/// How much a story in progress is lifted.
const IN_PROGRESS_LIFT: f32 = 0.1;
/// How many days it takes a story to be half as fresh.
const HALF_LIFE_DAYS: f64 = 7.0;

/// What the record of what was read and heard says of one source.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Affinity {
    pub source: NewsSourceId,
    /// From -1 to 1: 0 for a source nothing is known of.
    pub score: f32,
    /// Its stories finished.
    pub finished: u32,
    /// Its stories started at all.
    pub started: u32,
    /// Its stories started and left early, long enough ago to count as put
    /// down.
    pub dropped: u32,
    /// The person's own lean on it: -1, 0 or 1.
    pub lean: i8,
}

/// How much somebody would want one story, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryInterest {
    pub id: StoryId,
    /// From -1 to 1.
    pub score: f32,
    /// What it is ordered by, in words a person can check: a criterion it
    /// answered yes to, a goal, "You finish most of The Daily".
    pub reasons: Vec<String>,
    /// Whether the criteria as they are now have been answered for it.
    /// `false` also when there are no criteria.
    pub ranked: bool,
}

/// A list sorted For me: one page, best first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForMePage {
    pub stories: Vec<Story>,
    /// One for each of `stories`, in the same order.
    pub interest: Vec<StoryInterest>,
    /// How many of them are waiting for the criteria to be answered, which
    /// has been asked for: the order improves as they are.
    pub waiting: u32,
}

// ---- affinity -------------------------------------------------------------

/// What was done with one source's stories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Counts {
    finished: u32,
    started: u32,
    dropped: u32,
}

/// Whether somebody got as far as starting what `c` records: finished it,
/// is partway through it, or began it ([`STARTED_MS`] of a recording,
/// [`READ_STARTED`] of an article) and left it.
fn started(c: &Consumption, now: Timestamp) -> bool {
    if c.finished || c.in_progress(now) {
        return true;
    }
    match c.mode {
        ConsumeMode::Listen | ConsumeMode::Watch => {
            c.heard_ms() >= STARTED_MS || c.position_ms.unwrap_or(0) >= STARTED_MS
        }
        ConsumeMode::Read => c.progress >= READ_STARTED || c.scroll.unwrap_or(0.0) >= READ_STARTED,
    }
}

/// Started, not finished, under half done and not touched for
/// [`DROPPED_AFTER_DAYS`].
fn dropped(c: &Consumption, now: Timestamp) -> bool {
    !c.finished
        && c.progress < DROPPED_BELOW
        && c.last_at < now - SignedDuration::from_hours(24 * DROPPED_AFTER_DAYS)
        && started(c, now)
}

fn count<'a>(records: impl IntoIterator<Item = &'a Consumption>, now: Timestamp) -> Counts {
    let mut counts = Counts::default();
    for c in records {
        if !started(c, now) {
            continue;
        }
        counts.started += 1;
        if c.finished {
            counts.finished += 1;
        } else if dropped(c, now) {
            counts.dropped += 1;
        }
    }
    counts
}

/// The affinity of `source` with these counts and this lean: see the module
/// docs for the formula.
fn affinity_from(source: NewsSourceId, counts: Counts, lean: i8) -> Affinity {
    let lean = lean.clamp(-1, 1);
    let history = (counts.finished as f32 - DROPPED_WEIGHT * counts.dropped as f32)
        / (counts.started as f32 + SMOOTHING);
    let history = if history < 0.0 { history * 2.0 } else { history };
    let score = (history + LEAN_WEIGHT * f32::from(lean)).clamp(-1.0, 1.0);
    Affinity {
        source,
        score,
        finished: counts.finished,
        started: counts.started,
        dropped: counts.dropped,
        lean,
    }
}

/// Each record's source: the story's own, and for a record whose story is
/// gone the one source with exactly its name. A record of anything but a
/// story, or of a story that cannot be matched, is left out.
fn group_by_source<'a>(
    records: &'a [Consumption],
    story_source: &HashMap<StoryId, NewsSourceId>,
    sources: &[(NewsSourceId, String)],
) -> HashMap<NewsSourceId, Vec<&'a Consumption>> {
    let mut grouped: HashMap<NewsSourceId, Vec<&Consumption>> = HashMap::new();
    for c in records {
        let ContentRef::Story(story) = c.what else { continue };
        let source = story_source.get(&story).copied().or_else(|| {
            let mut named = sources.iter().filter(|(_, title)| *title == c.source);
            match (named.next(), named.next()) {
                (Some((id, _)), None) if !c.source.is_empty() => Some(*id),
                _ => None,
            }
        });
        if let Some(source) = source {
            grouped.entry(source).or_default().push(c);
        }
    }
    grouped
}

/// The affinity of every source that has a record or a lean.
fn affinities_from(
    records: &[Consumption],
    story_source: &HashMap<StoryId, NewsSourceId>,
    sources: &[(NewsSourceId, String)],
    lean_of: impl Fn(NewsSourceId) -> i8,
    leaning: &[NewsSourceId],
    now: Timestamp,
) -> HashMap<NewsSourceId, Affinity> {
    let grouped = group_by_source(records, story_source, sources);
    let mut out: HashMap<NewsSourceId, Affinity> = grouped
        .iter()
        .map(|(source, records)| {
            (*source, affinity_from(*source, count(records.iter().copied(), now), lean_of(*source)))
        })
        .collect();
    for source in leaning {
        out.entry(*source)
            .or_insert_with(|| affinity_from(*source, Counts::default(), lean_of(*source)));
    }
    out
}

/// What the Feed's record says of each source, as of `now`.
pub(super) fn affinities(
    vault: &Vault,
    now: Timestamp,
) -> CoreResult<HashMap<NewsSourceId, Affinity>> {
    let settings = vault.feed_settings()?;
    let query = ConsumedQuery {
        since: Some(now - SignedDuration::from_hours(24 * LOOKBACK_DAYS)),
        limit: RECORDS,
        ..Default::default()
    };
    let records = vault.consumptions(&query)?;
    let ids: Vec<StoryId> = records
        .iter()
        .filter_map(|c| if let ContentRef::Story(id) = c.what { Some(id) } else { None })
        .collect();
    let story_source: HashMap<StoryId, NewsSourceId> =
        vault.stories_by_id(&ids)?.into_iter().map(|s| (s.id, s.source_id)).collect();
    let sources: Vec<(NewsSourceId, String)> =
        vault.news_sources()?.into_iter().map(|s| (s.id, s.title)).collect();
    let leaning: Vec<NewsSourceId> = settings.leans.iter().map(|l| l.source).collect();
    Ok(affinities_from(
        &records,
        &story_source,
        &sources,
        |source| settings.lean_of(source),
        &leaning,
        now,
    ))
}

/// What the affinity of a source says in words a person can check; at most
/// two, the person's own say first.
pub(super) fn affinity_reasons(affinity: &Affinity, source: &str) -> Vec<String> {
    let mut out = Vec::new();
    if affinity.lean > 0 {
        out.push(format!("You asked for more of {source}"));
    }
    if affinity.finished >= FINISHES_AT_LEAST
        && affinity.finished as f32 >= FINISHES_SHARE * affinity.started as f32
    {
        out.push(format!("You finish most of {source}"));
    }
    out
}

// ---- the blend ------------------------------------------------------------

/// Where somebody stands with a story.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Standing {
    /// Not begun.
    Open,
    /// Partway through it.
    InProgress,
    /// Done with it.
    Finished,
}

/// How new a story is, from -1 to 1: 1 for one published just now, 0 at a
/// week, -1 in the limit. A story from the future is as new as one from now.
pub(super) fn freshness(published: Timestamp, now: Timestamp) -> f32 {
    let age_days = (now.as_millisecond() - published.as_millisecond()).max(0) as f64 / 86_400_000.0;
    (2.0 * 0.5f64.powf(age_days / HALF_LIFE_DAYS) - 1.0) as f32
}

/// One score from -1 to 1 from the criteria's rank (when the story has a
/// current one), the source's affinity and how new the story is. With a rank
/// they weigh 0.5, 0.35 and 0.15; without, 0.7 and 0.3. A finished story is
/// -1, which sorts it last; one partway through is lifted by 0.1.
pub(super) fn blend(rank: Option<f32>, affinity: f32, fresh: f32, standing: Standing) -> f32 {
    let base = match rank {
        Some(rank) => WITH_RANK.0 * rank + WITH_RANK.1 * affinity + WITH_RANK.2 * fresh,
        None => WITHOUT_RANK.0 * affinity + WITHOUT_RANK.1 * fresh,
    };
    match standing {
        Standing::Finished => -1.0,
        Standing::InProgress => (base + IN_PROGRESS_LIFT).clamp(-1.0, 1.0),
        Standing::Open => base.clamp(-1.0, 1.0),
    }
}

// ---- the list -------------------------------------------------------------

/// What one read of a list sorted For me comes to.
struct Scored {
    stories: Vec<Story>,
    interest: Vec<StoryInterest>,
    waiting: u32,
    /// The stories to ask the ranker to answer ahead of its own window.
    wanted: Vec<StoryId>,
}

fn read_for_me(
    vault: &Vault,
    query: &StoryQuery,
    now: Timestamp,
    limit: usize,
) -> CoreResult<Scored> {
    let setup = Setup::read(vault)?;
    let asks = setup.asks();
    let stories = vault.stories(query)?.stories;
    let refs: Vec<ContentRef> = stories.iter().map(|s| ContentRef::Story(s.id)).collect();
    let consumptions: HashMap<ContentRef, Consumption> =
        vault.consumptions_for(&refs)?.into_iter().map(|c| (c.what, c)).collect();
    let ranks: HashMap<ContentRef, _> = if asks {
        vault.ranks(&refs)?.into_iter().map(|r| (r.what, r)).collect()
    } else {
        HashMap::new()
    };
    let titles: HashMap<NewsSourceId, String> =
        vault.news_sources()?.into_iter().map(|s| (s.id, s.title)).collect();
    // The order is worth having without the record of what was read, so a
    // failure to read it is not the list's.
    let affinities = affinities(vault, now).unwrap_or_else(|e| {
        tracing::info!(error = %e, "could not work out what the shows are liked for");
        HashMap::new()
    });
    let mut scored: Vec<(Story, StoryInterest)> = stories
        .into_iter()
        .map(|story| {
            let what = ContentRef::Story(story.id);
            let rank = ranks.get(&what).filter(|r| r.fingerprint == setup.fingerprint);
            let interest = rank::story_interest(
                &setup,
                &story,
                rank,
                consumptions.get(&what),
                affinities.get(&story.source_id),
                titles.get(&story.source_id).map_or("", String::as_str),
                now,
            );
            (story, interest)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.1.score.total_cmp(&a.1.score).then_with(|| b.0.published_at.cmp(&a.0.published_at))
    });
    scored.truncate(limit);
    // Only what the ranker will answer is waited for: with no model to ask,
    // or for a newsletter mail's gate holds back, it never will, and the
    // count would never reach nought.
    let answerable = if asks { rank::answerable(vault) } else { None };
    // The gate last: for a newsletter it reads the message and its account.
    let unanswered = |story: &Story, interest: &StoryInterest| {
        !interest.ranked
            && !story.expired
            && !consumptions.get(&ContentRef::Story(story.id)).is_some_and(|c| c.finished)
            && answerable.as_ref().is_some_and(|answers| answers(story))
    };
    let unanswered: Vec<StoryId> =
        scored.iter().filter(|(s, i)| unanswered(s, i)).map(|(s, _)| s.id).collect();
    let waiting = unanswered.len() as u32;
    let wanted = unanswered.into_iter().take(MAX_WANTED).collect();
    let (stories, interest) = scored.into_iter().unzip();
    Ok(Scored { stories, interest, waiting, wanted })
}

/// The stories `query` finds, best first, at most `limit` (0 is
/// [`DEFAULT_LIMIT`]; never more than [`MAX_LIMIT`]). `query`'s cursor and
/// limit are ignored: this reads up to [`StoryQuery::MAX_LIMIT`] of the
/// newest that match and orders those.
pub async fn stories_for_me(
    svc: &Arc<Service>,
    query: StoryQuery,
    limit: u32,
) -> CommandResult<ForMePage> {
    let limit = match limit {
        0 => DEFAULT_LIMIT,
        n => n.min(MAX_LIMIT),
    } as usize;
    let vault = svc.require()?;
    let now = svc.now();
    let query = StoryQuery { before: None, limit: StoryQuery::MAX_LIMIT, ..query };
    let scored = blocking(move || Ok(read_for_me(&vault, &query, now, limit)?)).await?;
    if !scored.wanted.is_empty() {
        // Somebody is looking at these: the ranker answers them ahead of its
        // own window.
        rank::want(svc, scored.wanted);
    }
    Ok(ForMePage { stories: scored.stories, interest: scored.interest, waiting: scored.waiting })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::news::Span;

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn now() -> Timestamp {
        at("2026-12-15T12:00:00Z")
    }

    fn days_ago(n: i64) -> Timestamp {
        now() - SignedDuration::from_hours(24 * n)
    }

    fn record(story: StoryId, mode: ConsumeMode) -> Consumption {
        Consumption::new(ContentRef::Story(story), "x", mode)
    }

    fn done(days: i64) -> Consumption {
        let mut c = record(StoryId::new(), ConsumeMode::Listen);
        c.finished = true;
        c.progress = 1.0;
        c.last_at = days_ago(days);
        c
    }

    /// Heard a minute of, a given number of days ago.
    fn left(days: i64) -> Consumption {
        let mut c = record(StoryId::new(), ConsumeMode::Listen);
        c.heard = vec![Span { start_ms: 0, end_ms: 60_000 }];
        c.progress = 0.1;
        c.last_at = days_ago(days);
        c
    }

    fn counts(records: &[Consumption]) -> Counts {
        count(records, now())
    }

    #[test]
    fn finished_counts_for_and_dropped_against() {
        let source = NewsSourceId::new();
        let fan = counts(&[done(3), done(5), done(9), left(2)]);
        assert_eq!(fan, Counts { finished: 3, started: 4, dropped: 0 });
        let quitter = counts(&[left(30), left(40), left(50), done(60)]);
        assert_eq!(quitter, Counts { finished: 1, started: 4, dropped: 3 });
        let good = affinity_from(source, fan, 0);
        let bad = affinity_from(source, quitter, 0);
        assert!(good.score > 0.3, "{}", good.score);
        assert!(bad.score < 0.0, "{}", bad.score);
    }

    #[test]
    fn a_recent_or_far_along_story_is_not_dropped() {
        let mut far = left(30);
        far.progress = 0.7;
        let mut glanced = record(StoryId::new(), ConsumeMode::Read);
        glanced.progress = 0.01;
        glanced.last_at = days_ago(30);
        let got = counts(&[left(3), far, glanced]);
        assert_eq!(got, Counts { finished: 0, started: 2, dropped: 0 });
    }

    #[test]
    fn one_episode_does_not_decide_a_show() {
        let source = NewsSourceId::new();
        let one = affinity_from(source, counts(&[done(1)]), 0);
        let many = affinity_from(source, Counts { finished: 10, started: 10, dropped: 0 }, 0);
        assert!((one.score - 0.25).abs() < 1e-6, "{}", one.score);
        assert!(many.score > 0.7 && many.score < 1.0, "{}", many.score);
    }

    #[test]
    fn a_lean_moves_it_and_a_source_nothing_is_known_of_is_nought() {
        let source = NewsSourceId::new();
        assert_eq!(affinity_from(source, Counts::default(), 0).score, 0.0);
        assert_eq!(affinity_from(source, Counts::default(), 1).score, 0.5);
        assert_eq!(affinity_from(source, Counts::default(), -1).score, -0.5);
        let both = affinity_from(source, Counts { finished: 10, started: 10, dropped: 0 }, 1);
        assert_eq!(both.score, 1.0, "clamped");
        assert_eq!(both.lean, 1);
    }

    #[test]
    fn records_are_matched_to_a_source_by_story_or_failing_that_by_one_exact_name() {
        let (a, b, c) = (NewsSourceId::new(), NewsSourceId::new(), NewsSourceId::new());
        let sources =
            vec![(a, "The Daily".to_string()), (b, "Twice".to_string()), (c, "Twice".to_string())];
        let known = StoryId::new();
        let story_source = HashMap::from([(known, a)]);
        let mut by_story = done(1);
        by_story.what = ContentRef::Story(known);
        let mut by_name = done(1);
        by_name.source = "The Daily".into();
        let mut ambiguous = done(1);
        ambiguous.source = "Twice".into();
        let mut nameless = done(1);
        nameless.source = String::new();
        let mut file = done(1);
        file.what = ContentRef::File(jatayu_core::id::FileId::new());
        file.source = "The Daily".into();
        let records = vec![by_story, by_name, ambiguous, nameless, file];
        let got = affinities_from(&records, &story_source, &sources, |_| 0, &[b], now());
        assert_eq!(got[&a].finished, 2);
        assert!(!got.contains_key(&c));
        // A lean with no record is still an affinity.
        assert_eq!(got[&b].lean, 0);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn what_a_person_did_is_said_only_when_it_can_be_checked() {
        let source = NewsSourceId::new();
        let fan = affinity_from(source, Counts { finished: 4, started: 5, dropped: 0 }, 0);
        assert_eq!(affinity_reasons(&fan, "The Daily"), ["You finish most of The Daily"]);
        let few = affinity_from(source, Counts { finished: 2, started: 2, dropped: 0 }, 0);
        assert!(affinity_reasons(&few, "The Daily").is_empty());
        let dabbler = affinity_from(source, Counts { finished: 3, started: 9, dropped: 4 }, 0);
        assert!(affinity_reasons(&dabbler, "The Daily").is_empty(), "no negative reasons");
        let asked = affinity_from(source, Counts { finished: 4, started: 4, dropped: 0 }, 1);
        assert_eq!(
            affinity_reasons(&asked, "The Daily"),
            ["You asked for more of The Daily", "You finish most of The Daily"]
        );
        let less = affinity_from(source, Counts::default(), -1);
        assert!(affinity_reasons(&less, "The Daily").is_empty());
    }

    #[test]
    fn a_story_is_fresher_the_newer_it_is_with_a_half_life_of_a_week() {
        assert!((freshness(now(), now()) - 1.0).abs() < 1e-6);
        assert!(freshness(days_ago(7), now()).abs() < 1e-6);
        assert!(freshness(days_ago(1), now()) > freshness(days_ago(2), now()));
        assert!(freshness(days_ago(60), now()) < -0.99);
        assert_eq!(freshness(now() + SignedDuration::from_hours(5), now()), 1.0);
    }

    #[test]
    fn the_blend_weighs_the_rank_the_affinity_and_the_age() {
        let open = Standing::Open;
        assert!((blend(Some(1.0), 1.0, 1.0, open) - 1.0).abs() < 1e-6);
        assert!((blend(Some(0.8), 0.2, 0.0, open) - (0.4 + 0.07)).abs() < 1e-6);
        // Without a rank the other two carry it.
        assert!((blend(None, 1.0, 1.0, open) - 1.0).abs() < 1e-6);
        assert!((blend(None, 0.5, 0.0, open) - 0.35).abs() < 1e-6);
        assert!(blend(Some(-1.0), -1.0, -1.0, open) <= -1.0 + 1e-6);
        // Fresher is better, other things equal.
        assert!(blend(None, 0.0, 0.9, open) > blend(None, 0.0, 0.1, open));
    }

    #[test]
    fn a_finished_story_is_last_and_one_in_progress_is_lifted() {
        assert_eq!(blend(Some(1.0), 1.0, 1.0, Standing::Finished), -1.0);
        let base = blend(None, 0.2, 0.0, Standing::Open);
        let lifted = blend(None, 0.2, 0.0, Standing::InProgress);
        assert!((lifted - base - 0.1).abs() < 1e-6);
        assert_eq!(blend(Some(1.0), 1.0, 1.0, Standing::InProgress), 1.0, "clamped");
    }

    #[test]
    fn nothing_is_waited_for_when_no_model_can_answer() {
        use jatayu_core::news::{Criterion, FeedSettings, NewsSource, Ranking, SourceKind};
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let settings = FeedSettings {
            ranking: Ranking {
                criteria: vec![Criterion { id: "c1".into(), text: "about rust".into(), weight: 1 }],
                ..Ranking::default()
            },
            ..FeedSettings::default()
        };
        vault.save_feed_settings(&settings).unwrap();
        let source =
            NewsSource::new(SourceKind::Web { url: "https://example.com/a.xml".into() }, "A");
        vault.save_news_source(&source).unwrap();
        let key = vault.news_key(&format!("{}/one", source.id)).unwrap();
        let story = Story::new(source.id, key, "One", now());
        vault.insert_stories(&[(story, None)]).unwrap();

        assert!(Setup::read(&vault).unwrap().asks(), "criteria are written");
        let query = StoryQuery { limit: StoryQuery::MAX_LIMIT, ..StoryQuery::default() };
        let scored = read_for_me(&vault, &query, now(), 10).unwrap();
        assert_eq!(scored.stories.len(), 1);
        assert_eq!(scored.waiting, 0, "no model is set up to answer it");
        assert!(scored.wanted.is_empty());
    }
}
