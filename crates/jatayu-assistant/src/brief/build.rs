//! Gathering the digest from the vault.

use super::markdown::{day_said, overlaps, rested_from_the_night};
use super::*;
use jatayu_core::Result;
use jatayu_core::id::{
    AccountId, AreaId, EventId, GoalId, MailMessageId, NewsSourceId, ProjectId, StoryId, TaskId,
    ThreadId,
};
use jatayu_core::mail::availability::{self, Schedule};
use jatayu_core::mail::{MailboxRole, times};
use jatayu_core::measure::{Access, CountedTarget, measured_words};
use jatayu_core::meeting::identify::parse_attendee;
use jatayu_core::model::truncate_on_char_boundary;
use jatayu_core::news::{BodyOrigin, ContentRef, Story};
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::mail::ThreadFilter;
use jatayu_core::store::meetings::RecordingQuery;
use jatayu_core::store::news::StoryQuery;
use jatayu_core::store::purpose::{GoalQuery, PurposeWindow};
use jatayu_core::store::tasks::{BlockQuery, TaskQuery, TaskSort};
use jatayu_core::task::TaskStatus;
use jatayu_core::tracker::Period;
use jatayu_core::vault::Vault;
use jiff::civil::{Date, Time, time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, Zoned};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the service adds to a digest that the vault alone cannot answer.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// The forecast, already fetched, for the day the brief is about.
    pub weather: Option<BriefWeather>,
    /// Why there is no forecast, when the weather was asked for.
    pub weather_gap: Option<String>,
    /// Threads waiting on a reply, either way, from the accounts in
    /// [`Extras::mail_accounts`].
    pub follow_ups: Vec<BriefThread>,
    /// The mail accounts the assistant may read. Mail from any other account
    /// never reaches a brief.
    pub mail_accounts: Vec<AccountId>,
}

// ---- building the digest --------------------------------------------------

/// Build the digest for a brief made at `now`, covering what `spec` asks for.
///
/// Only the sections asked for are read, so a brief without mail never reads
/// mail. Everything here is a query the rest of the vault already answers; a
/// section whose query fails is left empty rather than failing the brief.
pub fn digest(vault: &Vault, spec: &BriefSpec, now: &Zoned, extras: Extras) -> Result<BriefDigest> {
    // A section about an app the person switched off is left out, as the
    // app is everywhere else: see `BriefSection::app`.
    let off = vault.apps_off();
    let trimmed;
    let spec = if off.is_empty() {
        spec
    } else {
        let mut kept = spec.clone();
        kept.sections.retain(|s| s.app().is_none_or(|app| !off.iter().any(|o| o == app)));
        trimmed = kept;
        &trimmed
    };
    let kind = spec.brief;
    let on = |app: &str| !off.iter().any(|o| o == app);
    // The podcast reads the Feed, not the day. With the Feed switched off it
    // has nothing to read, and the scheduler does not make an empty one.
    if kind == BriefKind::Podcast {
        if !on("feed") {
            return Ok(BriefDigest {
                kind,
                gaps: vec!["the Feed app is switched off".into()],
                ..Default::default()
            });
        }
        return Ok(podcast_digest(vault, spec, now, extras));
    }
    // What the sections below may read: the week ahead and the people on it
    // come from the calendar and the tasks, which are left alone while their
    // apps are switched off, as the sections named after them are.
    let calendars = vault.supports_calendars() && on("calendar");
    let task_list = vault.supports_tasks() && on("todo");
    let news = vault.supports_news() && on("feed");
    let today = now.date();
    let out_of_range =
        |e: jiff::Error| jatayu_core::Error::Invalid(format!("a day out of range: {e}"));
    let ahead = match kind {
        BriefKind::Evening => today.checked_add(Span::new().days(1)).map_err(out_of_range)?,
        BriefKind::Morning | BriefKind::Weekly | BriefKind::Podcast => today,
    };
    // The last day a brief looks at: the weekly brief's whole week.
    let until = today.checked_add(Span::new().days(kind.days_ahead())).map_err(out_of_range)?;
    let zone = now.time_zone().clone();
    let profile = vault.profile().unwrap_or_default();
    let mut d = BriefDigest {
        kind,
        day: Some(today),
        ahead: Some(ahead),
        until: (kind == BriefKind::Weekly).then_some(until),
        zone: now.time_zone().iana_name().unwrap_or("UTC").to_string(),
        made_at: Some(now.timestamp()),
        first_name: profile.first_name.trim().to_string(),
        sections: spec.sections.clone(),
        previous: previous_brief(vault, kind),
        ..Default::default()
    };
    let own = own_addresses(vault);
    d.plans = plans(vault, kind, today);

    let wants = |s: BriefSection| spec.covers(s);
    let needs_events = wants(BriefSection::Schedule) || wants(BriefSection::People);
    if needs_events && calendars {
        let events = events_on(vault, ahead, &own, &zone);
        d.blocks = blocks_on(vault, ahead);
        d.free = free_stretches(&events, &d.blocks, ahead, &zone, now.timestamp());
        d.events = shown(events);
        // The evening is read with the rest of today still to be lived: a
        // night shift or a late flight is tonight's, not tomorrow's.
        if kind == BriefKind::Evening && wants(BriefSection::Schedule) {
            d.tonight = events_on(vault, today, &own, &zone)
                .into_iter()
                .filter(|e| !e.all_day && e.end > now.timestamp())
                .take(MAX_DAY_EVENTS)
                .collect();
        }
    }
    // The days after today, for the weekly brief: its week ahead, and the
    // people on it.
    let mut later: Vec<BriefEvent> = Vec::new();
    if kind == BriefKind::Weekly
        && (wants(BriefSection::Week) || wants(BriefSection::People))
        && calendars
    {
        let mut day = ahead;
        while day < until {
            day = day.checked_add(Span::new().days(1)).map_err(out_of_range)?;
            let events = events_on(vault, day, &own, &zone);
            if wants(BriefSection::Week) {
                d.week.push(week_day(day, &events, &zone));
                let named = day.strftime("%A %-d %B");
                d.week_clashes.extend(
                    overlaps(&events, &zone).into_iter().map(|line| format!("{named}: {line}")),
                );
            }
            later.extend(events);
        }
        if wants(BriefSection::Week) && task_list {
            due_by_day(vault, &mut d.week);
        }
    }
    if wants(BriefSection::People) {
        let on: Vec<BriefEvent> = d.events.iter().cloned().chain(later).collect();
        d.people = people(vault, &on, &own, &extras, now);
        if !wants(BriefSection::Schedule) {
            // The people are drawn from the events; without the schedule
            // section the events themselves are not the brief's to show.
            d.free.clear();
        }
    }
    if wants(BriefSection::Tasks) && task_list {
        let last = if kind == BriefKind::Weekly { until } else { ahead };
        tasks(vault, ahead, last, today, &mut d);
        d.time_sensitive = time_sensitive(vault, now.timestamp(), now.time_zone(), today);
    }
    if wants(BriefSection::Review) {
        if kind == BriefKind::Weekly {
            last_week(vault, today, &zone, &mut d);
        } else {
            review(vault, today, now, &zone, &mut d);
        }
    }
    if wants(BriefSection::Mail) {
        if extras.mail_accounts.is_empty() {
            d.gaps.push("mail: no mail account is shared with the assistant".into());
        } else {
            (d.mail, d.mail_more) = waiting_mail(&extras.follow_ups);
            // Against every follow-up, so one that was cut does not come back
            // as merely unread.
            let (unread, listed) =
                unread_important(vault, &extras.mail_accounts, &extras.follow_ups);
            d.unread_important = unread;
            d.mail.extend(listed);
            let kept = calendars
                .then(|| Kept::on_the_calendar(vault, now.timestamp(), today, &zone, &own))
                .flatten();
            d.mail_facts = mail_facts(vault, &extras.mail_accounts, &own, &d.mail, kept.as_ref());
            settle_people(&mut d);
        }
    }
    if wants(BriefSection::Weather) {
        d.weather = extras.weather.clone();
        if d.weather.is_none() {
            d.gaps.push(format!(
                "weather: {}",
                extras.weather_gap.clone().unwrap_or_else(|| "no forecast could be had".into())
            ));
        }
    }
    if (wants(BriefSection::Goals) || wants(BriefSection::Tidbit)) && vault.supports_purpose() {
        d.active_goals = active_goals(vault);
    }
    if wants(BriefSection::Goals) {
        d.goals = goals(vault, today);
        // How each goal stands, which the targets above do not say: the
        // weekly brief's goals section is about the goals, not only the
        // measured part of them.
        if kind == BriefKind::Weekly && vault.supports_purpose() {
            d.goal_progress = goal_progress(vault, today, until, &zone);
        }
    }
    if wants(BriefSection::Occasions) {
        d.occasions = occasions(vault, today, &vault.person_tz());
    }
    if wants(BriefSection::Reading) && news {
        d.stories = stories(vault, now);
    }
    if wants(BriefSection::Growth) {
        d.growth = growth(vault, now, kind);
    }
    Ok(d)
}

/// The plans a `kind` brief made on `today` is read against. An evening brief
/// closes today and opens tomorrow, which can be another week, so it reads
/// both. A weekly one is about the seven days from tomorrow, whatever day it is
/// made on, so it reads the week most of them fall in -- the one its middle is
/// in -- and the month and quarter around it.
fn plans(vault: &Vault, kind: BriefKind, today: Date) -> Vec<String> {
    let after = |days: i64| today.checked_add(Span::new().days(days)).unwrap_or(today);
    let wanted: Vec<(Period, Date)> = match kind {
        BriefKind::Weekly => {
            [Period::Quarter, Period::Month, Period::Week].map(|p| (p, after(4))).to_vec()
        }
        BriefKind::Morning => vec![(Period::Week, today), (Period::Day, today)],
        BriefKind::Evening => [today, after(1)]
            .into_iter()
            .flat_map(|day| [(Period::Week, day), (Period::Day, day)])
            .collect(),
        BriefKind::Podcast => Vec::new(),
    };
    let mut seen = HashSet::new();
    wanted
        .into_iter()
        .filter_map(|(period, day)| vault.period_plan(period, day).ok().flatten())
        .filter(|e| seen.insert(e.id))
        .filter_map(|e| crate::dream::plan_for_run(&e, crate::dream::PLAN_BUDGET_CHARS))
        .collect()
}

/// The feedback facts for a `kind` brief made at `now`: none unless the assistant is
/// on and dreaming and the person has not turned feedback off, and none when
/// there is nothing to say -- the section is then left out rather than
/// filled.
fn growth(vault: &Vault, now: &Zoned, kind: BriefKind) -> Option<BriefGrowth> {
    use jatayu_core::agent::growth::{Cadence, GrowthAbout};
    let settings = vault.agent_settings().ok()?;
    if !(settings.enabled && settings.dreaming && settings.growth.cadence != Cadence::Off) {
        return None;
    }
    let book = vault.assistant_book().ok()?;
    let today = jatayu_core::agent::proactive::owner_day(now.timestamp(), now.time_zone());
    let about = |a: &Option<GrowthAbout>| match a {
        Some(GrowthAbout::Person { email, name }) => {
            name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| email.clone())
        }
        Some(GrowthAbout::Meeting { title, .. }) | Some(GrowthAbout::Story { title, .. }) => {
            title.clone()
        }
        None => String::new(),
    };
    let mut out = BriefGrowth { note: None, look_back: None, week_theme: None };
    if let Some(note) = book.growth.current(today) {
        out.note = Some(BriefGrowthNote {
            theme: note.theme.clone(),
            observation: note.observation.clone(),
            suggestion: note.suggestion.clone(),
            about: about(&note.about),
        });
    } else if let Some(due) = book.growth.due(today).first() {
        out.look_back = Some(BriefLookBack {
            suggestion: due.suggestion.clone(),
            since: due.tried_on,
            about: about(&due.about),
        });
    }
    if kind == BriefKind::Weekly {
        // The weekly brief is Sunday's, the morning the weekly dream chooses
        // the theme for the week ahead -- which `week_theme` counts as
        // today's. Weeks start on Monday, as everywhere feedback is kept.
        out.week_theme =
            book.growth.week_theme(today, jiff::civil::Weekday::Monday).map(|w| w.text.clone());
    }
    (out.note.is_some() || out.look_back.is_some() || out.week_theme.is_some()).then_some(out)
}

/// The digest for the daily podcast: the stories that arrived since the last
/// one, newest first, each with what it says, held to what fits `minutes`.
///
/// Stories come from `spec.podcast.sources` -- every source followed when it
/// names none -- and are the ones that *arrived* ([`Story::fetched_at`], not
/// when they were published) since the last podcast that has its audio, minus
/// a little overlap. A podcast that never got its audio told nobody anything,
/// so what it covered is covered again. What that podcast listed is left out
/// by name, and so is anything the person has finished reading or hearing.
/// A newsletter -- a story that points at a mail message -- is read only when
/// the message is in an account [`Extras::mail_accounts`] names, the gate the
/// brief's Mail section uses. A part that cannot be read is left out and said
/// in [`BriefDigest::gaps`], never a failure: an empty digest is the caller's
/// to skip.
pub fn podcast_digest(vault: &Vault, spec: &BriefSpec, now: &Zoned, extras: Extras) -> BriefDigest {
    let podcast = spec.podcast.clone().unwrap_or_default();
    let profile = vault.profile().unwrap_or_default();
    let mut d = BriefDigest {
        kind: BriefKind::Podcast,
        day: Some(now.date()),
        ahead: Some(now.date()),
        zone: now.time_zone().iana_name().unwrap_or("UTC").to_string(),
        made_at: Some(now.timestamp()),
        first_name: profile.first_name.trim().to_string(),
        previous: previous_brief(vault, BriefKind::Podcast),
        ..Default::default()
    };
    let mut gaps = Vec::new();
    d.podcast = Some(podcast_stories(vault, &podcast, now, &extras, &mut gaps));
    d.gaps = gaps;
    d
}

/// The last podcast that has its audio: when its digest was made, and the
/// stories it told.
fn last_podcast(vault: &Vault) -> Option<(Timestamp, HashSet<StoryId>)> {
    let routine = vault.brief_routine(BriefKind::Podcast).ok()??;
    let runs = vault
        .runs(&jatayu_core::store::routines::RunQuery {
            routine_id: Some(routine.id),
            limit: Some(10),
            ..Default::default()
        })
        .ok()?;
    let brief = runs.into_iter().find_map(|r| r.brief.filter(|b| b.audio.is_some()))?;
    let made = brief.digest.made_at?;
    let told = brief
        .digest
        .podcast
        .map(|p| p.stories.iter().map(|s| s.story_id).collect())
        .unwrap_or_default();
    Some((made, told))
}

fn podcast_stories(
    vault: &Vault,
    podcast: &PodcastBrief,
    now: &Zoned,
    extras: &Extras,
    gaps: &mut Vec<String>,
) -> PodcastDigest {
    let mut out = PodcastDigest {
        minutes: podcast.minutes,
        words: podcast.words(),
        speakers: podcast.speakers.clone(),
        ..Default::default()
    };
    if !vault.supports_news() {
        gaps.push("feed: this vault keeps no Feed".into());
        return out;
    }
    let at = now.timestamp().as_second();
    let earliest = at - PODCAST_MAX_DAYS * 86_400;
    let (since, told) = match last_podcast(vault) {
        Some((made, told)) => {
            ((made.as_second() - PODCAST_OVERLAP_HOURS * 3_600).max(earliest), told)
        }
        None => (at - PODCAST_FIRST_HOURS * 3_600, HashSet::new()),
    };
    let Ok(since) = Timestamp::from_second(since) else { return out };
    out.since = Some(since);

    let sources: BTreeMap<_, _> =
        vault.news_sources().unwrap_or_default().into_iter().map(|s| (s.id, s.title)).collect();
    let gone = podcast.sources.iter().filter(|id| !sources.contains_key(id)).count();
    if gone > 0 {
        gaps.push(format!(
            "feed: {gone} of the sources chosen for the podcast are no longer followed"
        ));
    }
    // What *arrived* since: a story published long before it reached the Feed
    // -- a newsletter filed late, a show followed this morning -- is as new to
    // the listener as one published a minute ago. The store filters on the
    // publication date, so it is asked for a wider window, and the arrival is
    // checked here.
    let Ok(wider) = Timestamp::from_second(since.as_second() - PODCAST_LATE_DAYS * 86_400) else {
        return out;
    };
    let Ok(page) = vault.stories(&StoryQuery {
        sources: podcast.sources.clone(),
        since: Some(wider),
        limit: StoryQuery::MAX_LIMIT,
        ..Default::default()
    }) else {
        return out;
    };

    // What the person has already finished, in a read of its own.
    let mut finished: HashSet<StoryId> = HashSet::new();
    let refs: Vec<ContentRef> = page.stories.iter().map(|s| ContentRef::Story(s.id)).collect();
    for chunk in refs.chunks(100) {
        for c in vault.consumptions_for(chunk).unwrap_or_default() {
            if let (true, ContentRef::Story(id)) = (c.finished, c.what) {
                finished.insert(id);
            }
        }
    }

    // Who is left after what was told, what was finished, and the mail gate;
    // newest first, as the store gives them.
    let mut withheld = 0u32;
    let mut candidates: Vec<Story> = Vec::new();
    for story in page.stories {
        if story.fetched_at < since || told.contains(&story.id) {
            continue;
        }
        if finished.contains(&story.id) {
            out.heard_already += 1;
            continue;
        }
        if let Some(message) = story.mail_message {
            let allowed = vault
                .mail_message(message)
                .is_ok_and(|m| extras.mail_accounts.contains(&m.account_id));
            if !allowed {
                withheld += 1;
                continue;
            }
        }
        candidates.push(story);
    }
    if withheld > 0 {
        gaps.push(if extras.mail_accounts.is_empty() {
            "newsletters: no mail account is shared with the assistant".into()
        } else {
            format!(
                "newsletters: {withheld} from accounts the assistant may not read were left out"
            )
        });
    }

    // No one source takes the whole podcast -- unless it is the only one.
    let budget = podcast.story_budget();
    let distinct = candidates.iter().map(|s| s.source_id).collect::<HashSet<_>>().len();
    let per_source = if distinct > 1 { (budget / 3).max(3) } else { budget };
    let mut taken: BTreeMap<NewsSourceId, usize> = BTreeMap::new();
    let mut chosen: Vec<Story> = Vec::new();
    for story in candidates {
        let n = taken.entry(story.source_id).or_insert(0);
        if *n >= per_source {
            out.left_out += 1;
            continue;
        }
        *n += 1;
        chosen.push(story);
    }

    // What each says. Reading a body costs a decrypt, so stop once there is
    // enough -- a story known by its title alone is held to a third of the
    // list, and goes after the ones with something to say.
    let (mut told_in_full, mut bare): (Vec<PodcastStory>, Vec<PodcastStory>) =
        (Vec::new(), Vec::new());
    let mut chars = 0usize;
    let looked_at = budget * 3;
    for (n, story) in chosen.into_iter().enumerate() {
        if n >= looked_at || told_in_full.len() >= budget || chars >= PODCAST_TOTAL_CHARS {
            out.left_out += 1;
            continue;
        }
        let (excerpt, from) = podcast_excerpt(vault, &story);
        let item = PodcastStory {
            story_id: story.id,
            title: jatayu_core::hidden::strip_hidden(&story.title).into_owned(),
            source: sources.get(&story.source_id).cloned().unwrap_or_default(),
            url: story.url.clone(),
            published_at: story.published_at,
            episode: story.media.is_some(),
            excerpt,
            from,
        };
        if item.excerpt.is_empty() {
            bare.push(item);
        } else {
            chars += item.excerpt.chars().count();
            told_in_full.push(item);
        }
    }
    let room = budget.saturating_sub(told_in_full.len()).min(budget / 3);
    out.left_out += bare.len().saturating_sub(room) as u32;
    bare.truncate(room);
    told_in_full.extend(bare);
    out.stories = told_in_full;
    for story in &out.stories {
        if !story.source.is_empty() && !out.sources.contains(&story.source) {
            out.sources.push(story.source.clone());
        }
    }
    out
}

/// What a story says, as plain text held to a length, and where that was read
/// from: a newsletter issue's own words, an episode's article written from its
/// transcript, an article's body, the feed's summary, or -- when there is none
/// of those -- nothing, and the title stands alone.
fn podcast_excerpt(vault: &Vault, story: &Story) -> (String, ExcerptFrom) {
    let clean = |text: &str, chars: usize| {
        let text = jatayu_core::hidden::strip_hidden(text);
        truncate_on_char_boundary(&text.split_whitespace().collect::<Vec<_>>().join(" "), chars)
    };
    if let Some(message) = story.mail_message {
        if let Ok(body) = vault.body(message) {
            let text = clean(&body.text, PODCAST_EXCERPT_CHARS);
            if !text.is_empty() {
                return (text, ExcerptFrom::Newsletter);
            }
        }
    } else if story.has_body
        && let Ok(Some(body)) = vault.story_body(story.id)
    {
        let (chars, from) = match body.origin {
            BodyOrigin::Transcript => (PODCAST_TRANSCRIPT_CHARS, ExcerptFrom::Transcript),
            _ => (PODCAST_EXCERPT_CHARS, ExcerptFrom::Article),
        };
        let text = clean(&body.text, chars);
        if !text.is_empty() {
            return (text, from);
        }
    }
    let text = clean(&story.summary, PODCAST_EXCERPT_CHARS);
    if text.is_empty() { (text, ExcerptFrom::Title) } else { (text, ExcerptFrom::Summary) }
}

/// The newest finished run that kept a brief of `kind`. Asked for none in
/// particular -- "my brief" -- it is the newest of the three about the day: the
/// daily podcast is a quarter of an hour of the Feed, a different thing, and is
/// only ever asked for by name.
pub fn newest(
    vault: &Vault,
    kind: Option<BriefKind>,
) -> Result<Option<jatayu_core::routine::RoutineRun>> {
    if kind.is_some() {
        return Ok(vault.briefs(kind, 1)?.into_iter().next());
    }
    // A few, newest first, so a podcast made a minute ago does not hide the
    // morning's brief.
    Ok(vault
        .briefs(None, 8)?
        .into_iter()
        .find(|r| r.brief.as_ref().is_some_and(|b| b.kind != BriefKind::Podcast)))
}

/// The last brief of this kind's headline, and its tidbit, so today's can be
/// told not to say the same thing again.
fn previous_brief(vault: &Vault, kind: BriefKind) -> Option<String> {
    let routine = vault.routines().ok()?.into_iter().find(|r| r.kind.brief_kind() == Some(kind))?;
    // The newest few, whatever became of them: a filter on the outcome is
    // finished outside the store, which would then read the whole log.
    let runs = vault
        .runs(&jatayu_core::store::routines::RunQuery {
            routine_id: Some(routine.id),
            limit: Some(10),
            ..Default::default()
        })
        .ok()?;
    let brief = runs.into_iter().find_map(|r| r.brief)?;
    let mut out = format!("\"{}\" ({})", brief.headline, brief.day);
    if let Some(tidbit) = brief.parts.iter().find(|p| p.section == Some(BriefSection::Tidbit)) {
        out.push_str(&format!(
            "; its tidbit: {}",
            truncate_on_char_boundary(&plain(&tidbit.body), 200)
        ));
    }
    Some(out)
}

/// The person's own addresses, from their accounts, lower-cased: who is left
/// out of "who you are meeting".
pub fn own_addresses(vault: &Vault) -> HashSet<String> {
    vault
        .accounts()
        .unwrap_or_default()
        .into_iter()
        .flat_map(|a| {
            let mut all = vec![a.address.clone()];
            all.extend(a.identities.iter().map(|identity| identity.address.clone()));
            all
        })
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .collect()
}

pub(crate) fn events_on(
    vault: &Vault,
    day: Date,
    own: &HashSet<String>,
    tz: &TimeZone,
) -> Vec<BriefEvent> {
    // Events carry a local date in their own calendar's zone, which can be a
    // day either side of the person's. Look a day wider, then keep what
    // really falls on their day.
    let query = EventQuery {
        visible_only: true,
        from: Some(day.yesterday().unwrap_or(day)),
        to: Some(day.tomorrow().unwrap_or(day)),
        ..Default::default()
    };
    let Ok(events) = vault.events(&query) else {
        return Vec::new();
    };
    let start = day.at(0, 0, 0, 0).to_zoned(tz.clone()).ok().map(|z| z.timestamp());
    let end = day
        .tomorrow()
        .ok()
        .and_then(|d| d.at(0, 0, 0, 0).to_zoned(tz.clone()).ok())
        .map(|z| z.timestamp());
    let calendars: BTreeMap<_, _> =
        vault.calendars().unwrap_or_default().into_iter().map(|c| (c.id, c)).collect();
    let mut out: Vec<BriefEvent> = events
        .into_iter()
        .filter(|e| {
            if e.all_day {
                e.local_date <= day && e.end_date >= day
            } else {
                start.is_none_or(|start| e.end > start) && end.is_none_or(|end| e.start < end)
            }
        })
        .filter(|e| e.status != jatayu_core::EventStatus::Cancelled)
        // Declined by the person: not on their day.
        .filter(|e| !declined(e, own))
        .map(|e| {
            let calendar = calendars.get(&e.calendar_id);
            let guests = guest_names(&e, own);
            let url = format!("{} {} {}", e.url, e.location, e.description).to_ascii_lowercase();
            BriefEvent {
                id: e.id,
                calendar_id: e.calendar_id,
                title: jatayu_core::hidden::strip_hidden(&e.title).into_owned(),
                start: e.start,
                end: e.end,
                all_day: e.all_day,
                location: jatayu_core::hidden::strip_hidden(&e.location).into_owned(),
                color: calendar.map(|c| c.color.clone()).unwrap_or_default(),
                calendar: calendar.map(|c| c.name.clone()).unwrap_or_default(),
                guests,
                organizer: e.organizer.clone(),
                busy: e.busy,
                video: [
                    "meet.google.com",
                    "zoom.us",
                    "teams.microsoft.com",
                    "webex.com",
                    "whereby.com",
                ]
                .iter()
                .any(|host| url.contains(host)),
                clash: false,
            }
        })
        .collect();
    out.sort_by_key(|e| (!e.all_day, e.start));
    // Clashes: two busy, timed events that overlap.
    for i in 0..out.len() {
        for j in 0..out.len() {
            if i == j {
                continue;
            }
            let (a, b) = (&out[i], &out[j]);
            if a.all_day || b.all_day || !a.busy || !b.busy {
                continue;
            }
            if a.start < b.end && b.start < a.end {
                out[i].clash = true;
            }
        }
    }
    out
}

/// The events a brief keeps to show: every timed one up to a generous cap,
/// and a few all-day ones. Cut only after everything that counts the day --
/// free time, meeting load -- has been worked out from the whole list, so a
/// day of holidays and birthdays cannot push the last meetings out of it.
fn shown(events: Vec<BriefEvent>) -> Vec<BriefEvent> {
    let (all_day, timed): (Vec<_>, Vec<_>) = events.into_iter().partition(|e| e.all_day);
    all_day.into_iter().take(MAX_ALL_DAY).chain(timed.into_iter().take(MAX_TIMED)).collect()
}

/// Whether the person said no to `event`.
fn declined(event: &jatayu_core::Event, own: &HashSet<String>) -> bool {
    event.guests.iter().any(|g| {
        own.contains(&g.key()) && g.response == Some(jatayu_core::mail::AttendeeResponse::Declined)
    })
}

/// Everybody on `event` but the person, by name where there is one.
fn guest_names(event: &jatayu_core::Event, own: &HashSet<String>) -> Vec<String> {
    if !event.guests.is_empty() {
        return event
            .guests
            .iter()
            .filter(|g| !own.contains(&g.key()))
            .map(
                |g| {
                    if g.name.trim().is_empty() {
                        g.email.clone()
                    } else {
                        g.name.trim().to_string()
                    }
                },
            )
            .collect();
    }
    event
        .attendees
        .iter()
        .filter(|a| {
            let (_, email) = parse_attendee(a);
            email.is_none_or(|e| !own.contains(&e.to_ascii_lowercase()))
        })
        .map(|a| match parse_attendee(a) {
            (Some(name), _) => name,
            (None, Some(email)) => email,
            (None, None) => a.trim().to_string(),
        })
        .collect()
}

fn blocks_on(vault: &Vault, day: Date) -> Vec<BriefBlock> {
    let Ok(blocks) =
        vault.blocks(&BlockQuery { from: Some(day), to: Some(day), ..Default::default() })
    else {
        return Vec::new();
    };
    let mut out: Vec<BriefBlock> = blocks
        .into_iter()
        .filter(|b| !b.all_day)
        .map(|b| BriefBlock {
            title: jatayu_core::hidden::strip_hidden(&b.title).into_owned(),
            start: b.start,
            end: b.end,
            purpose: purpose_label(vault, b.purpose),
        })
        .collect();
    out.sort_by_key(|b| b.start);
    out.truncate(MAX_ITEMS);
    out
}

/// The gaps of at least [`MIN_FREE_MINUTES`] between busy events and set-aside
/// time, between eight and eight on `day` -- and, on today, not before now.
pub fn free_stretches(
    events: &[BriefEvent],
    blocks: &[BriefBlock],
    day: Date,
    zone: &TimeZone,
    now: Timestamp,
) -> Vec<FreeStretch> {
    let at = |t: Time| day.to_datetime(t).to_zoned(zone.clone()).ok().map(|z| z.timestamp());
    let (Some(mut from), Some(until)) = (at(DAY_STARTS), at(DAY_ENDS)) else { return Vec::new() };
    if now > from {
        // Rounded up to the next quarter hour, so a gap does not start at 07:03.
        let quarter = 15 * 60;
        let rounded = (now.as_second() + quarter - 1) / quarter * quarter;
        from = Timestamp::from_second(rounded).unwrap_or(now);
    }
    let mut busy: Vec<(Timestamp, Timestamp)> = events
        .iter()
        .filter(|e| !e.all_day && e.busy)
        .map(|e| (e.start, e.end))
        .chain(blocks.iter().map(|b| (b.start, b.end)))
        // The hours after a night through are for sleeping it off, and
        // calling them free has work planned into them.
        .chain(rested_from_the_night(events, day, zone))
        .collect();
    busy.sort();
    let mut out = Vec::new();
    let mut cursor = from;
    let mut push = |start: Timestamp, end: Timestamp| {
        let minutes = (end.as_second() - start.as_second()) / 60;
        if minutes >= MIN_FREE_MINUTES {
            out.push(FreeStretch { start, end, minutes: minutes as u32 });
        }
    };
    for (start, end) in busy {
        if end <= cursor {
            continue;
        }
        if start >= until {
            break;
        }
        if start > cursor {
            push(cursor, start.min(until));
        }
        cursor = cursor.max(end);
    }
    if cursor < until {
        push(cursor, until);
    }
    out
}

fn people(
    vault: &Vault,
    events: &[BriefEvent],
    own: &HashSet<String>,
    extras: &Extras,
    now: &Zoned,
) -> Vec<BriefPerson> {
    // Everybody on a meeting small enough to be about its people, in the
    // order their first meeting comes, once each.
    let first = events
        .first()
        .map(|e| e.start.to_zoned(now.time_zone().clone()).date())
        .unwrap_or(now.date());
    let last =
        events.last().map(|e| e.end.to_zoned(now.time_zone().clone()).date()).unwrap_or(now.date());
    let Ok(raw) = vault.events(&EventQuery {
        visible_only: true,
        from: Some(first.yesterday().unwrap_or(first)),
        to: Some(last.tomorrow().unwrap_or(last)),
        ..Default::default()
    }) else {
        return Vec::new();
    };
    let wanted: HashSet<EventId> = events.iter().filter(|e| !e.all_day).map(|e| e.id).collect();
    let mut on_day: Vec<_> = raw.into_iter().filter(|e| wanted.contains(&e.id)).collect();
    on_day.sort_by_key(|e| e.start);

    let mut people: Vec<BriefPerson> = Vec::new();
    for event in &on_day {
        let guests: Vec<(String, String)> = if event.guests.is_empty() {
            event
                .attendees
                .iter()
                .map(|a| {
                    let (name, email) = parse_attendee(a);
                    (name.unwrap_or_default(), email.unwrap_or_default().to_ascii_lowercase())
                })
                .collect()
        } else {
            event.guests.iter().map(|g| (g.name.trim().to_string(), g.key())).collect()
        };
        let guests: Vec<_> = guests
            .into_iter()
            .filter(|(n, e)| !(n.is_empty() && e.is_empty()) && !own.contains(e))
            .collect();
        if guests.len() > MAX_GUESTS_FOR_PEOPLE {
            continue;
        }
        let title = jatayu_core::hidden::strip_hidden(&event.title).into_owned();
        for (name, email) in guests {
            let found = people.iter_mut().find(|p| {
                (!email.is_empty() && p.email == email)
                    || (!name.is_empty() && p.name.eq_ignore_ascii_case(&name))
            });
            match found {
                Some(p) => {
                    if !p.meetings.contains(&title) {
                        p.meetings.push(title.clone());
                    }
                }
                None => people.push(BriefPerson {
                    name: if name.is_empty() { email.clone() } else { name },
                    email,
                    meetings: vec![title.clone()],
                    next_at: Some(event.start),
                    ..Default::default()
                }),
            }
        }
    }
    people.truncate(MAX_PEOPLE);
    if people.is_empty() {
        return people;
    }

    // Their cards on the Contacts shelf, matched by address, then by name.
    let contacts = vault.contacts().unwrap_or_default();
    for p in &mut people {
        let card = contacts.iter().find(|c| {
            let email = c
                .facts
                .get(jatayu_core::keepintouch::FACT_EMAIL)
                .map(|e| e.trim().to_ascii_lowercase());
            (!p.email.is_empty() && email.as_deref() == Some(p.email.as_str()))
                || c.title.trim().eq_ignore_ascii_case(p.name.trim())
        });
        if let Some(card) = card {
            if p.name.contains('@') {
                p.name = card.title.clone();
            }
            p.relationship = card.facts.get("relationship").cloned().unwrap_or_default();
            p.company = card.facts.get("company").cloned().unwrap_or_default();
            p.circle =
                card.facts.get(jatayu_core::keepintouch::FACT_CIRCLE).cloned().unwrap_or_default();
            let logs = vault
                .logs(&jatayu_core::store::library::LogQuery::for_item(card.id))
                .unwrap_or_default();
            p.last_contact = jatayu_core::keepintouch::last_catch_up(&logs).map(|l| l.date);
        }
    }

    // The last meeting note with each of them.
    if vault.supports_meetings() {
        let cutoff = Timestamp::from_second(now.timestamp().as_second() - LAST_MET_DAYS * 86_400)
            .unwrap_or(Timestamp::MIN);
        let recordings = vault
            .recordings(&RecordingQuery {
                stages: vec![jatayu_core::meeting::Stage::Done.as_str().to_string()],
                from: Some(cutoff),
                limit: Some(300),
                ..Default::default()
            })
            .unwrap_or_default();
        for p in &mut people {
            let latest = recordings
                .iter()
                .filter(|r| r.note_id.is_some() && r.started_at < now.timestamp())
                .filter(|r| {
                    r.event.as_ref().is_some_and(|e| {
                        e.attendees.iter().any(|a| {
                            let (name, email) = parse_attendee(a);
                            match email {
                                Some(email) if !p.email.is_empty() => {
                                    email.eq_ignore_ascii_case(&p.email)
                                }
                                _ => name.is_some_and(|n| n.eq_ignore_ascii_case(&p.name)),
                            }
                        })
                    })
                })
                .max_by_key(|r| r.started_at);
            if let Some(r) = latest
                && let Some(note_id) = r.note_id
                && let Ok(note) = vault.note(note_id)
            {
                let text = note.body.plain_text();
                p.last_note = Some(BriefNoteRef {
                    title: note.display_title(),
                    day: r.started_at.to_zoned(now.time_zone().clone()).date(),
                    excerpt: truncate_on_char_boundary(
                        &text.split_whitespace().collect::<Vec<_>>().join(" "),
                        NOTE_EXCERPT_CHARS,
                    ),
                });
            }
        }
    }

    // A thread from them waiting on a reply.
    for p in &mut people {
        p.waiting_on_you = extras.follow_ups.iter().any(|t| {
            t.waiting == MailWaiting::OnYou
                && (t.with.to_ascii_lowercase().contains(&p.email) && !p.email.is_empty()
                    || t.with.eq_ignore_ascii_case(&p.name))
        });
    }
    people
}

/// The most tasks due in its week a weekly brief lists. A day's list is cut at
/// [`MAX_ITEMS`]; cut a week there and its later days, or its earlier ones,
/// are simply not in it.
const MAX_WEEK_DUE: usize = 24;

/// How many days past the one it is about a morning or evening brief looks for
/// deadlines that need a start now.
const COMING_DAYS: i64 = 3;

/// How much of a task's notes the digest quotes.
const TASK_NOTE_CHARS: usize = 180;

/// The least estimate worth saying that no time is set aside for.
const PLAN_WORTHY_MINUTES: u32 = 30;

/// What is due from `ahead` to `last`, what is due just after, and what was due
/// before.
fn tasks(vault: &Vault, ahead: Date, last: Date, today: Date, d: &mut BriefDigest) {
    let open: Vec<TaskStatus> = TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect();
    let mine = |t: &jatayu_core::Task| t.assignee == jatayu_core::task::Assignee::Owner;
    let between = |from: Option<Date>, to: Date, limit: u32| {
        let found = vault
            .tasks(&TaskQuery {
                due_from: from,
                due_to: Some(to),
                statuses: open.clone(),
                limit: Some(limit),
                ..Default::default()
            })
            .unwrap_or_default();
        let mut found: Vec<_> = found.into_iter().filter(mine).collect();
        // By day first -- for one day that changes nothing -- then by weight.
        found
            .sort_by_key(|t| (t.due_date, std::cmp::Reverse(t.priority), t.due_time, t.sort_order));
        found
    };
    let mut due = between(Some(ahead), last, 200);
    let cap = if d.kind == BriefKind::Weekly { MAX_WEEK_DUE } else { MAX_ITEMS };
    d.due_more = due.len().saturating_sub(cap) as u32;
    due.truncate(cap);

    let mut coming = Vec::new();
    if d.kind != BriefKind::Weekly
        && let Ok(from) = last.checked_add(Span::new().days(1))
        && let Ok(to) = last.checked_add(Span::new().days(COMING_DAYS))
    {
        coming = between(Some(from), to, 50);
        coming.truncate(MAX_ITEMS);
    }

    // Before the day the brief looks at: before today in the morning and the
    // weekly brief, and in the evening today's own that are still open too --
    // the one thing that slipped today is the thing to decide tonight.
    let mut overdue = match ahead.checked_sub(Span::new().days(1)) {
        Ok(before) => between(None, before, 500),
        Err(_) => Vec::new(),
    };
    d.overdue_count = overdue.len() as u32;
    d.overdue_days =
        overdue.iter().filter(|t| !t.time_sensitive).filter_map(|t| t.due_date).collect();
    // Which are listed: the weighty and the newly slipped. Oldest first alone
    // kept what has been ignored for a month and dropped yesterday's. The week's
    // review lists what slipped in it, so there the older ones come first.
    let reviewed = (d.kind == BriefKind::Weekly && d.sections.contains(&BriefSection::Review))
        .then(|| today.checked_sub(Span::new().days(7)).ok())
        .flatten();
    let elsewhere = |due: Option<Date>| due.zip(reviewed).is_some_and(|(due, from)| due >= from);
    overdue.sort_by_key(|t| {
        (elsewhere(t.due_date), std::cmp::Reverse(t.priority), std::cmp::Reverse(t.due_date))
    });
    overdue.truncate(MAX_ITEMS);
    overdue.sort_by_key(|t| (t.due_date, std::cmp::Reverse(t.priority)));

    let planned: HashSet<TaskId> = vault
        .blocks(&BlockQuery { from: Some(today), to: Some(last), ..Default::default() })
        .unwrap_or_default()
        .iter()
        .filter_map(|b| b.subject.task_id())
        .collect();
    for t in due.iter().chain(&overdue).chain(&coming) {
        let note = excerpt_of(&t.notes, TASK_NOTE_CHARS);
        if !note.is_empty() {
            d.task_notes.insert(t.id, note);
        }
        if t.estimate_minutes.is_some_and(|m| m >= PLAN_WORTHY_MINUTES) && !planned.contains(&t.id)
        {
            d.unplanned.insert(t.id);
        }
    }
    d.due = due.iter().map(|t| task(vault, t)).collect();
    d.overdue = overdue.iter().map(|t| task(vault, t)).collect();
    d.coming = coming.iter().map(|t| task(vault, t)).collect();
}

/// Somebody's words on one line, with nothing hidden in them, held to a
/// length. One line, so that what they wrote cannot pass for a heading.
fn excerpt_of(text: &str, chars: usize) -> String {
    let text = jatayu_core::hidden::strip_hidden(text);
    truncate_on_char_boundary(&text.split_whitespace().collect::<Vec<_>>().join(" "), chars)
}

/// The person's time-sensitive tasks due in the next week, or overdue, as
/// lines in the wording of their reminders, soonest deadline first.
fn time_sensitive(
    vault: &Vault,
    now: Timestamp,
    zone: &jiff::tz::TimeZone,
    today: Date,
) -> Vec<String> {
    let Ok(week) = today.checked_add(Span::new().days(7)) else { return Vec::new() };
    let found = vault
        .tasks(&TaskQuery { has_due: Some(true), due_to: Some(week), ..TaskQuery::open() })
        .unwrap_or_default();
    let mut found: Vec<_> = found
        .into_iter()
        .filter(|t| t.time_sensitive && t.assignee == jatayu_core::task::Assignee::Owner)
        .collect();
    found.sort_by_key(|t| jatayu_core::deadline::deadline(t, zone));
    found.truncate(MAX_ITEMS);
    found
        .iter()
        .map(|t| {
            let title = jatayu_core::hidden::strip_hidden(&t.title);
            let mut line = format!("{title}: {}", jatayu_core::deadline::describe(t, now, zone));
            // "Due in 4 days" leaves the day to be counted out, and a small
            // model counts it wrong.
            if let Some(due) = t.due_date {
                line.push_str(&format!(" ({})", day_said(due, today)));
            }
            let note = excerpt_of(&t.notes, TASK_NOTE_CHARS);
            if !note.is_empty() {
                line.push_str(&format!(". Note: {note}"));
            }
            line
        })
        .collect()
}

fn task(vault: &Vault, t: &jatayu_core::Task) -> BriefTask {
    BriefTask {
        id: t.id,
        title: jatayu_core::hidden::strip_hidden(&t.title).into_owned(),
        due: t.due_date,
        due_time: t.due_time,
        priority: t.priority,
        purpose: purpose_label(vault, t.purpose),
        estimate_minutes: t.estimate_minutes,
        time_sensitive: t.time_sensitive,
    }
}

/// One day of the week ahead, from its events. An event still running from the
/// night before is listed, and counted on the day it began and not again.
fn week_day(day: Date, events: &[BriefEvent], zone: &TimeZone) -> BriefDay {
    let timed: Vec<&BriefEvent> = events.iter().filter(|e| !e.all_day).collect();
    let busy: Vec<&&BriefEvent> =
        timed.iter().filter(|e| e.busy && e.start.to_zoned(zone.clone()).date() >= day).collect();
    BriefDay {
        date: Some(day),
        meetings: busy.len() as u32,
        minutes: busy
            .iter()
            .map(|e| ((e.end.as_second() - e.start.as_second()) / 60).max(0) as u32)
            .sum(),
        all_day: events.iter().filter(|e| e.all_day).map(|e| e.title.clone()).collect(),
        events: timed
            .iter()
            .take(MAX_DAY_EVENTS)
            .map(|e| BriefDayEvent {
                title: e.title.clone(),
                start: e.start,
                end: e.end,
                guests: e.guests.len() as u32,
                location: e.location.clone(),
                color: e.color.clone(),
            })
            .collect(),
        due: Vec::new(),
    }
}

/// Put each day's due tasks on the week's days.
fn due_by_day(vault: &Vault, week: &mut [BriefDay]) {
    let (Some(first), Some(last)) =
        (week.first().and_then(|d| d.date), week.last().and_then(|d| d.date))
    else {
        return;
    };
    let tasks = vault
        .tasks(&TaskQuery {
            due_from: Some(first),
            due_to: Some(last),
            statuses: TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect(),
            limit: Some(200),
            ..Default::default()
        })
        .unwrap_or_default();
    for t in tasks.iter().filter(|t| t.assignee == jatayu_core::task::Assignee::Owner) {
        if let Some(day) = week.iter_mut().find(|d| d.date == t.due_date)
            && day.due.len() < MAX_DAY_EVENTS
        {
            day.due.push(jatayu_core::hidden::strip_hidden(&t.title).into_owned());
        }
    }
}

/// The weekly brief's review: the seven days before today -- what was
/// finished, and the Karma they came to.
fn last_week(vault: &Vault, today: Date, zone: &TimeZone, d: &mut BriefDigest) {
    let Ok(from) = today.checked_sub(Span::new().days(7)) else { return };
    let Ok(to) = today.checked_sub(Span::new().days(1)) else { return };
    if vault.supports_tasks()
        && let Ok(tasks) = vault.tasks(&TaskQuery {
            sort: TaskSort::UpdatedDesc,
            statuses: vec![TaskStatus::Done],
            limit: Some(300),
            ..Default::default()
        })
    {
        d.done = tasks
            .iter()
            .filter(|t| t.assignee == jatayu_core::task::Assignee::Owner)
            .filter(|t| !t.is_session())
            .filter(|t| {
                t.completed_at.is_some_and(|at| {
                    let day = at.to_zoned(zone.clone()).date();
                    day >= from && day <= to
                })
            })
            .take(MAX_ITEMS)
            .map(|t| task(vault, t))
            .collect();
    }
    if vault.supports_tasks() {
        d.slipped = slipped(vault, from, to, today);
    }
    if vault.supports_purpose() {
        d.areas_last_week = areas_last_week(vault, from, to);
    }
    if let Ok(report) = vault.karma(from, to, today) {
        d.karma_today = Some(report.days.iter().map(|day| day.net).sum());
    }
}

/// What was due from `from` to `to` and is still open: "what slipped" in the
/// weekly brief's review, which the finished list alone cannot answer. Theirs
/// only -- a task the assistant has to do is not something they slipped on --
/// oldest first, each with how late it is and what it is for.
fn slipped(vault: &Vault, from: Date, to: Date, today: Date) -> Vec<String> {
    let Ok(tasks) = vault.tasks(&TaskQuery {
        due_from: Some(from),
        due_to: Some(to),
        statuses: TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect(),
        limit: Some(200),
        ..Default::default()
    }) else {
        return Vec::new();
    };
    let mut open: Vec<_> =
        tasks.into_iter().filter(|t| t.assignee == jatayu_core::task::Assignee::Owner).collect();
    open.sort_by_key(|t| (t.due_date, std::cmp::Reverse(t.priority), t.sort_order));
    let total = open.len();
    let mut out: Vec<String> = open
        .iter()
        .take(MAX_ITEMS)
        .map(|t| {
            let mut line = task_line(&task(vault, t));
            if let Some(due) = t.due_date {
                let late = (today - due).get_days();
                if late > 0 {
                    let on = due.strftime("%A %-d %B");
                    line.push_str(&format!(" -- was due {on}, {late} day(s) late"));
                }
            }
            line
        })
        .collect();
    if total > MAX_ITEMS {
        out.push(format!("and {} more", total - MAX_ITEMS));
    }
    out
}

/// Where the time went from `from` to `to`, by area, one line each: what was
/// done, and what was planned beside it. A goal's time is its area's, and an
/// area with no time at all gets a line that says so -- "Fun: nothing" is the
/// honest line a weekly review exists to give. Time filed under nothing is
/// said last, because it is most of a life and a report that dropped it would
/// flatter the rest.
fn areas_last_week(vault: &Vault, from: Date, to: Date) -> Vec<String> {
    let Ok(areas) = vault.areas() else { return Vec::new() };
    let Ok(rows) = vault.time_by_purpose(PurposeWindow::new(from, to)) else {
        return Vec::new();
    };
    let goal_area: HashMap<GoalId, AreaId> = vault
        .goals(&GoalQuery::default())
        .unwrap_or_default()
        .into_iter()
        .map(|g| (g.id, g.area_id))
        .collect();
    let mut minutes: HashMap<AreaId, (u64, u64)> = HashMap::new();
    let mut unfiled = (0u64, 0u64);
    for row in rows {
        let area = match row.purpose {
            Some(jatayu_core::purpose::Purpose::Area { id }) => Some(id),
            Some(jatayu_core::purpose::Purpose::Goal { id }) => goal_area.get(&id).copied(),
            None => None,
        };
        let sum = match area {
            Some(id) => minutes.entry(id).or_default(),
            None => &mut unfiled,
        };
        sum.0 += row.actual_minutes;
        sum.1 += row.planned_minutes;
    }
    let mut out: Vec<String> = areas
        .iter()
        .filter(|a| !a.archived)
        .map(|a| {
            let (actual, planned) = minutes.get(&a.id).copied().unwrap_or_default();
            format!("{}: {}", a.name, time_said(actual, planned))
        })
        .collect();
    if unfiled.0 > 0 || unfiled.1 > 0 {
        out.push(format!("Not filed under an area: {}", time_said(unfiled.0, unfiled.1)));
    }
    out
}

/// "31 h actual (35 h planned)", "nothing", "none done (2 h planned)".
fn time_said(actual: u64, planned: u64) -> String {
    match (actual, planned) {
        (0, 0) => "nothing".to_string(),
        (0, p) => format!("none done ({} planned)", hours_said(p)),
        (a, 0) => format!("{} actual", hours_said(a)),
        (a, p) => format!("{} actual ({} planned)", hours_said(a), hours_said(p)),
    }
}

/// Minutes as a person says a stretch of work: "45 min", "31 h", "1.5 h".
fn hours_said(minutes: u64) -> String {
    if minutes < 60 {
        return format!("{minutes} min");
    }
    // To a tenth of an hour, rounded: 95 minutes is 1.6 h, not 1 h 35.
    let tenths = (minutes * 10 + 30) / 60;
    if tenths.is_multiple_of(10) {
        format!("{} h", tenths / 10)
    } else {
        format!("{}.{} h", tenths / 10, tenths % 10)
    }
}

/// How each active goal stands as the week starts, one line a goal: when it
/// was last touched, what is open and done and due on it, and the projects
/// under it -- the delegated ones, and those with nothing moving, said as
/// such. What the weekly brief's goals section is about; the digest's
/// goal targets are only the measured part of it.
///
/// A task counts toward a goal by the rule everything else in the purpose
/// domain uses: its own purpose, else its project's.
fn goal_progress(vault: &Vault, today: Date, until: Date, zone: &TimeZone) -> Vec<String> {
    let Ok(goals) = vault.goals(&GoalQuery {
        statuses: vec![jatayu_core::purpose::GoalStatus::Active],
        ..Default::default()
    }) else {
        return Vec::new();
    };
    if goals.is_empty() {
        return Vec::new();
    }
    let areas: HashMap<AreaId, String> =
        vault.areas().unwrap_or_default().into_iter().map(|a| (a.id, a.name)).collect();
    let projects =
        if vault.supports_tasks() { vault.projects().unwrap_or_default() } else { Vec::new() };
    let project_purpose: HashMap<ProjectId, Option<jatayu_core::purpose::Purpose>> =
        projects.iter().map(|p| (p.id, p.purpose)).collect();
    let open = if vault.supports_tasks() {
        vault
            .tasks(&TaskQuery {
                statuses: TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect(),
                limit: Some(500),
                ..Default::default()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let done = if vault.supports_tasks() {
        vault
            .tasks(&TaskQuery {
                sort: TaskSort::UpdatedDesc,
                statuses: vec![TaskStatus::Done],
                limit: Some(300),
                ..Default::default()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let purpose_of = |t: &jatayu_core::Task| {
        jatayu_core::purpose::resolve([
            t.purpose,
            t.project_id.and_then(|p| project_purpose.get(&p).copied().flatten()),
        ])
    };
    let finished_on =
        |t: &jatayu_core::Task| t.completed_at.map(|at| at.to_zoned(zone.clone()).date());
    let week_ago = today.checked_sub(Span::new().days(7)).unwrap_or(today);
    let stalled_since = today.checked_sub(Span::new().days(STALLED_PROJECT_DAYS)).unwrap_or(today);

    let mut out = Vec::new();
    for goal in goals.iter().take(MAX_GOAL_LINES) {
        let mine = Some(goal.purpose());
        let activity = vault.goal_activity(goal.id).ok();
        let touched = match activity.as_ref().and_then(|a| a.last_touched) {
            Some(at) => {
                let days = (today - at.to_zoned(zone.clone()).date()).get_days();
                match days {
                    ..=0 => "last touched today".to_string(),
                    1 => "last touched 1 day ago".to_string(),
                    n => format!("last touched {n} days ago"),
                }
            }
            None => "not touched yet".to_string(),
        };
        let open_here = activity
            .as_ref()
            .map(|a| a.open_tasks)
            .unwrap_or_else(|| open.iter().filter(|t| purpose_of(t) == mine).count() as u64);
        let done_last_week = done
            .iter()
            .filter(|t| purpose_of(t) == mine)
            .filter(|t| finished_on(t).is_some_and(|d| d >= week_ago && d < today))
            .count();
        let due_this_week = open
            .iter()
            .filter(|t| purpose_of(t) == mine)
            .filter(|t| t.due_date.is_some_and(|d| d >= today && d <= until))
            .count();
        let area = areas.get(&goal.area_id).cloned().unwrap_or_default();
        let mut line =
            if area.is_empty() { goal.title.clone() } else { format!("{} ({area})", goal.title) };
        line.push_str(&format!(
            ": {touched}; open tasks {open_here}; done last week {done_last_week}; due this \
             week {due_this_week}"
        ));
        let mut under: Vec<String> = Vec::new();
        for project in projects
            .iter()
            .filter(|p| p.purpose == mine && p.status == jatayu_core::task::ProjectStatus::Active)
            .take(MAX_PROJECTS_PER_GOAL)
        {
            let mut notes: Vec<String> = Vec::new();
            if let Some(due) = project.due_date {
                let days = (due - today).get_days();
                notes.push(if (0..=7).contains(&days) {
                    format!("due {}", due.strftime("%a"))
                } else {
                    format!("due {}", due.strftime("%-d %b"))
                });
            }
            if project.tags.iter().any(|t| t.trim().eq_ignore_ascii_case(DELEGATED_TAG)) {
                notes.push(format!("#{DELEGATED_TAG}"));
            }
            let open_in = open.iter().filter(|t| t.project_id == Some(project.id)).count();
            let lately = done
                .iter()
                .filter(|t| t.project_id == Some(project.id))
                .any(|t| finished_on(t).is_some_and(|d| d >= stalled_since));
            if open_in == 0 {
                notes.push("no open tasks".into());
            } else if !lately {
                notes.push(format!("no task ticked off in {STALLED_PROJECT_DAYS} days"));
            }
            under.push(if notes.is_empty() {
                jatayu_core::hidden::strip_hidden(&project.name).into_owned()
            } else {
                format!(
                    "{} ({})",
                    jatayu_core::hidden::strip_hidden(&project.name),
                    notes.join(", ")
                )
            });
        }
        if !under.is_empty() {
            line.push_str(&format!("; projects: {}", under.join(", ")));
        }
        out.push(line);
    }
    out
}

fn review(vault: &Vault, today: Date, now: &Zoned, zone: &TimeZone, d: &mut BriefDigest) {
    if vault.supports_tasks()
        && let Ok(tasks) = vault.tasks(&TaskQuery {
            sort: TaskSort::UpdatedDesc,
            statuses: vec![TaskStatus::Done],
            limit: Some(200),
            ..Default::default()
        })
    {
        d.done = tasks
            .iter()
            .filter(|t| t.assignee == jatayu_core::task::Assignee::Owner)
            .filter(|t| !t.is_session())
            .filter(|t| t.completed_at.is_some_and(|at| at.to_zoned(zone.clone()).date() == today))
            .take(MAX_ITEMS)
            .map(|t| task(vault, t))
            .collect();
    }
    if vault.supports_calendars() {
        let query = EventQuery {
            visible_only: true,
            from: Some(today.yesterday().unwrap_or(today)),
            to: Some(today.tomorrow().unwrap_or(today)),
            ..Default::default()
        };
        let day_start = today.at(0, 0, 0, 0).to_zoned(zone.clone()).ok().map(|z| z.timestamp());
        let day_end = today
            .tomorrow()
            .ok()
            .and_then(|d| d.at(0, 0, 0, 0).to_zoned(zone.clone()).ok())
            .map(|z| z.timestamp());
        if let Ok(events) = vault.events(&query) {
            let own = own_addresses(vault);
            d.met = events
                .iter()
                .filter(|e| {
                    !e.all_day
                        && e.busy
                        && e.end <= now.timestamp()
                        && day_start.is_none_or(|start| e.end > start)
                        && day_end.is_none_or(|end| e.start < end)
                })
                .filter(|e| e.status != jatayu_core::EventStatus::Cancelled && !declined(e, &own))
                .take(MAX_ITEMS)
                .map(|e| {
                    format!(
                        "{} {}",
                        clock(e.start, zone),
                        jatayu_core::hidden::strip_hidden(&e.title)
                    )
                })
                .collect();
        }
    }
    if vault.supports_meetings() {
        d.meeting_notes = meeting_notes_today(vault, today, now, zone);
    }
    if let Ok(report) = vault.karma(today, today, today) {
        d.karma_today = Some(report.today);
    }
}

/// The meetings recorded today whose notes are finished: the title and the
/// note's id, so the evening's review can read one. The digest's own list of
/// today's meetings is only their titles, which say nothing about what was
/// left to do; the notes do.
fn meeting_notes_today(vault: &Vault, today: Date, now: &Zoned, zone: &TimeZone) -> Vec<String> {
    let Some(start) =
        today.to_datetime(time(0, 0, 0, 0)).to_zoned(zone.clone()).ok().map(|z| z.timestamp())
    else {
        return Vec::new();
    };
    let Ok(recordings) = vault.recordings(&RecordingQuery {
        stages: vec![jatayu_core::meeting::Stage::Done.as_str().to_string()],
        from: Some(start),
        limit: Some(50),
        ..Default::default()
    }) else {
        return Vec::new();
    };
    recordings
        .iter()
        .filter(|r| r.started_at <= now.timestamp())
        .filter_map(|r| {
            let note = r.note_id?;
            Some(format!("\"{}\" (note {note})", jatayu_core::hidden::strip_hidden(&r.title)))
        })
        .take(MAX_ITEMS)
        .collect()
}

/// The most threads waiting on the person a digest lists, and the most they are
/// waiting on. Separate, so that nothing they owe is ever dropped to make room
/// for something they do not.
const MAX_WAITING_ON_YOU: usize = 16;
const MAX_WAITING_ON_THEM: usize = 5;

/// How much of a waiting message the digest quotes: enough to hold what was
/// asked and by when.
const SAID_CHARS: usize = 260;

/// The most threads read per account in looking for a later word.
const LATER_THREADS: usize = 150;

/// The follow-ups a digest keeps, the person's turn first, and how many of
/// theirs did not fit.
fn waiting_mail(follow_ups: &[BriefThread]) -> (Vec<BriefThread>, u32) {
    let (mut yours, theirs): (Vec<_>, Vec<_>) =
        follow_ups.iter().cloned().partition(|t| t.waiting == MailWaiting::OnYou);
    let more = yours.len().saturating_sub(MAX_WAITING_ON_YOU) as u32;
    yours.truncate(MAX_WAITING_ON_YOU);
    yours.extend(theirs.into_iter().take(MAX_WAITING_ON_THEM));
    (yours, more)
}

/// One sent or received message, as far as finding a later word needs.
struct Word {
    at: Timestamp,
    from: String,
    to: Vec<String>,
    thread: ThreadId,
    subject: String,
    message: MailMessageId,
    snippet: String,
}

/// What each listed thread says, and whether the two have written to each
/// other about it since under another subject.
fn mail_facts(
    vault: &Vault,
    accounts: &[AccountId],
    own: &HashSet<String>,
    threads: &[BriefThread],
    kept: Option<&Kept>,
) -> HashMap<ThreadId, BriefThreadFacts> {
    let oldest = threads.iter().filter(|t| t.waiting != MailWaiting::Unread).map(|t| t.since).min();
    let recent = oldest.map(|since| words_since(vault, accounts, since)).unwrap_or_default();
    let lower = |a: &str| a.trim().to_ascii_lowercase();
    let mut out = HashMap::new();
    for t in threads {
        let Ok((_, messages)) = vault.thread(t.thread_id) else { continue };
        let Some(newest) = messages.iter().filter(|m| !m.flags.draft).max_by_key(|m| m.date) else {
            continue;
        };
        let others: Vec<String> = match t.waiting {
            MailWaiting::OnYou => vec![lower(&newest.from.email)],
            _ => newest.to.iter().map(|a| lower(&a.email)).filter(|a| !own.contains(a)).collect(),
        };
        let later = later_word(&recent, t, &others, own).map(|w| BriefLaterMail {
            subject: excerpt_of(&w.subject, 80),
            at: w.at,
            said: said(vault, w.message, &w.snippet),
        });
        let whole = whole_words(vault, newest.id, &newest.snippet);
        let times = match (t.waiting, kept) {
            (MailWaiting::OnYou, Some(kept)) => kept.named_in(&whole, newest.date),
            _ => Vec::new(),
        };
        let said = excerpt_of(&whole, SAID_CHARS);
        out.insert(t.thread_id, BriefThreadFacts { said, later, times });
    }
    out
}

/// The newest message, outside `thread` and after it began waiting, going the
/// way that could have closed it: from one of `others` to the person when they
/// are the one waiting, and from the person to them when a reply is owed.
fn later_word<'a>(
    recent: &'a [Word],
    thread: &BriefThread,
    others: &[String],
    own: &HashSet<String>,
) -> Option<&'a Word> {
    recent
        .iter()
        .filter(|w| w.thread != thread.thread_id && w.at > thread.since)
        .filter(|w| match thread.waiting {
            MailWaiting::OnThem => others.contains(&w.from) && w.to.iter().any(|a| own.contains(a)),
            MailWaiting::OnYou => own.contains(&w.from) && w.to.iter().any(|a| others.contains(a)),
            MailWaiting::Unread => false,
        })
        .max_by_key(|w| w.at)
}

/// The messages in the Inbox and Sent of `accounts` since `since`.
fn words_since(vault: &Vault, accounts: &[AccountId], since: Timestamp) -> Vec<Word> {
    let mut out = Vec::new();
    for &account in accounts {
        let inbox = vault.mail_inbox(account).ok().flatten();
        let sent = vault
            .mailboxes(account)
            .unwrap_or_default()
            .into_iter()
            .find(|m| m.role == MailboxRole::Sent)
            .map(|m| m.id);
        let mut seen: HashSet<ThreadId> = HashSet::new();
        for mailbox in [inbox, sent].into_iter().flatten() {
            let Ok(page) = vault.list_threads(mailbox, &ThreadFilter::default(), None, 100) else {
                continue;
            };
            for thread in page.threads.iter().filter(|t| t.last_date > since) {
                if seen.len() >= LATER_THREADS || !seen.insert(thread.id) {
                    continue;
                }
                let Ok((_, messages)) = vault.thread(thread.id) else { continue };
                for m in messages.into_iter().filter(|m| !m.flags.draft && m.date > since) {
                    out.push(Word {
                        at: m.date,
                        from: m.from.email.trim().to_ascii_lowercase(),
                        to: m
                            .to
                            .iter()
                            .chain(&m.cc)
                            .map(|a| a.email.trim().to_ascii_lowercase())
                            .collect(),
                        thread: m.thread_id,
                        subject: m.subject,
                        message: m.id,
                        snippet: m.snippet,
                    });
                }
            }
        }
    }
    out
}

/// What is on the person's calendar for the weeks a mail is likely to ask
/// about, for saying whether a time it names suits.
struct Kept {
    schedule: Schedule,
    today: Date,
    zone: TimeZone,
}

impl Kept {
    /// `None` where nothing says how their time is spent, or what does is not up to
    /// date: an hour nothing is known about is not a free one.
    fn on_the_calendar(
        vault: &Vault,
        now: Timestamp,
        today: Date,
        zone: &TimeZone,
        own: &HashSet<String>,
    ) -> Option<Kept> {
        let last = today.checked_add(Span::new().days(availability::DAYS_AHEAD)).ok()?;
        let shown: Vec<_> = vault.calendars().ok()?.into_iter().filter(|c| c.visible).collect();
        if shown.iter().any(|c| !availability::is_current(c, now)) {
            return None;
        }
        let feeds: HashSet<_> =
            shown.iter().filter(|c| c.origin.account_id().is_none()).map(|c| c.id).collect();
        let query = EventQuery { visible_only: true, ..EventQuery::between(today, last) };
        let events = vault.events(&query).ok()?;
        // A feed of holidays and nothing else says nothing about their time.
        if feeds.len() == shown.len() && events.iter().all(|e| e.all_day) {
            return None;
        }
        let mut schedule = Schedule::through(last);
        for event in &events {
            schedule.add_event(event, feeds.contains(&event.calendar_id), false, own);
        }
        Some(Kept { schedule, today, zone: zone.clone() })
    }

    /// The times `text`, written at `at`, names that are still to come, each
    /// with what is on the calendar then.
    fn named_in(&self, text: &str, at: Timestamp) -> Vec<String> {
        const MOST: usize = 4;
        times::named(text, at.to_zoned(self.zone.clone()).date())
            .iter()
            .filter(|n| n.from.is_some() && n.day >= self.today)
            .filter_map(|n| self.schedule.look_up(n, &self.zone))
            .take(MOST)
            .collect()
    }
}

/// The start of a message's own words.
fn said(vault: &Vault, message: MailMessageId, snippet: &str) -> String {
    excerpt_of(&whole_words(vault, message, snippet), SAID_CHARS)
}

/// A message's own words, from its body where it has been fetched, and its
/// list preview where it has not.
fn whole_words(vault: &Vault, message: MailMessageId, snippet: &str) -> String {
    vault
        .body(message)
        .ok()
        .map(|body| {
            let cut: Vec<(u32, u32)> =
                body.quoted_ranges.iter().copied().chain(body.signature_range).collect();
            own_words(&body.text, &cut)
        })
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| snippet.to_string())
}

/// `text` without the byte ranges in `cut` or the mail quoted under it: a
/// reply's question is its own, not the one it answers.
fn own_words(text: &str, cut: &[(u32, u32)]) -> String {
    let kept: String = text
        .char_indices()
        .filter(|(i, _)| !cut.iter().any(|&(a, b)| *i >= a as usize && *i < b as usize))
        .map(|(_, c)| c)
        .collect();
    kept.lines()
        .take_while(|l| {
            let l = l.trim();
            !(l.starts_with("-----Original") || (l.starts_with("On ") && l.ends_with("wrote:")))
        })
        .filter(|l| !l.trim_start().starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Somebody the person has written to since their waiting mail, in another
/// thread, is not said to be waiting beside their meeting.
fn settle_people(d: &mut BriefDigest) {
    for p in d.people.iter_mut().filter(|p| p.waiting_on_you) {
        let theirs: Vec<&BriefThread> = d
            .mail
            .iter()
            .filter(|t| t.waiting == MailWaiting::OnYou && t.with.eq_ignore_ascii_case(&p.name))
            .collect();
        let answered =
            |t: &&BriefThread| d.mail_facts.get(&t.thread_id).is_some_and(|f| f.later.is_some());
        if !theirs.is_empty() && theirs.iter().all(answered) {
            p.waiting_on_you = false;
        }
    }
}

/// Unread Priority and Important threads in the accounts the assistant may
/// read: how many, and the newest few not already listed as follow-ups.
fn unread_important(
    vault: &Vault,
    accounts: &[AccountId],
    listed: &[BriefThread],
) -> (u32, Vec<BriefThread>) {
    let already: HashSet<ThreadId> = listed.iter().map(|t| t.thread_id).collect();
    let mut count = 0;
    let mut out = Vec::new();
    for &account in accounts {
        for category in
            [jatayu_core::mail::Category::Priority, jatayu_core::mail::Category::Important]
        {
            let Ok(page) = vault.threads_in_category(account, category, None, 50) else { continue };
            for t in page.threads.iter().filter(|t| t.unread_count > 0) {
                count += 1;
                if already.contains(&t.id) {
                    continue;
                }
                let from = t
                    .participants
                    .first()
                    .map(|a| if a.name.is_empty() { a.email.clone() } else { a.name.clone() })
                    .unwrap_or_default();
                out.push(BriefThread {
                    thread_id: t.id,
                    subject: jatayu_core::hidden::strip_hidden(&t.subject).into_owned(),
                    with: from,
                    waiting: MailWaiting::Unread,
                    since: t.last_date,
                });
            }
        }
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.since));
    out.truncate(MAX_ITEMS / 2);
    (count, out)
}

fn active_goals(vault: &Vault) -> Vec<String> {
    let Ok(goals) = vault.goals(&GoalQuery {
        statuses: vec![jatayu_core::purpose::GoalStatus::Active],
        ..Default::default()
    }) else {
        return Vec::new();
    };
    goals
        .into_iter()
        .take(MAX_ITEMS)
        .map(|g| {
            let area = vault.area(g.area_id).map(|a| a.name).unwrap_or_default();
            goal_line(&area, &g)
        })
        .collect()
}

/// One goal as the digest says it: `title (area) -- the first line of its
/// notes -- by the day they hope it is true`.
///
/// The notes' first line is the point. It is where somebody writes how much a
/// goal matters ("Tier 1 -- ...") and what done looks like, and without it a
/// brief has no way to tell the goal that matters most from the one that
/// matters least. Cut to [`GOAL_NOTE_CHARS`]: the rest of the notes is not the
/// brief's business.
fn goal_line(area: &str, goal: &jatayu_core::purpose::Goal) -> String {
    let mut line =
        if area.is_empty() { goal.title.clone() } else { format!("{} ({area})", goal.title) };
    if let Some(first) = goal.notes.lines().map(str::trim).find(|l| !l.is_empty()) {
        line.push_str(" -- ");
        line.push_str(&truncate_on_char_boundary(first, GOAL_NOTE_CHARS));
    }
    if let Some(horizon) = goal.horizon {
        line.push_str(&format!(" -- by {horizon}"));
    }
    line
}

fn goals(vault: &Vault, today: Date) -> Vec<BriefGoal> {
    let Ok(goals) = vault.goals(&GoalQuery::open()) else { return Vec::new() };
    // A brief is the assistant speaking first.
    let Ok(measured) = vault.target_lines(&Access::everything().unprompted(), &goals, today) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for CountedTarget { line, points } in measured {
        // With nothing measured there is nothing to say: not a miss.
        if line.tracker.archived || points == Some(0) {
            continue;
        }
        let tracker = &line.tracker;
        let target = &line.target;
        let p = &line.progress;
        let limit = target.min.is_none() && target.max.is_some();
        out.push(BriefGoal {
            tracker_id: tracker.id,
            name: tracker.name.clone(),
            color: tracker.color.clone(),
            icon: tracker.icon.clone(),
            target: target.describe(&tracker.unit),
            value: p.value,
            aim: target.min.or(target.max),
            limit,
            from: p.from,
            to: p.to,
            standing: match p.standing {
                jatayu_core::tracker::Standing::Short => "short",
                jatayu_core::tracker::Standing::Within => "within",
                jatayu_core::tracker::Standing::Over => "over",
            }
            .into(),
            on_pace: p.on_pace,
            so_far: points.map(|n| measured_words(tracker, p.value, n, target.tally)),
        });
    }
    // What is short of its pace first: it is the one worth a line.
    out.sort_by_key(|g| match (g.standing.as_str(), g.limit) {
        ("short", false) => 0,
        ("within", false) => 1,
        _ => 2,
    });
    out.truncate(MAX_ITEMS);
    out
}

fn occasions(vault: &Vault, today: Date, tz: &str) -> Vec<BriefOccasion> {
    let mut out = Vec::new();
    let contacts = vault.contacts().unwrap_or_default();
    for card in &contacts {
        let Some(born) = card
            .facts
            .get(jatayu_core::keepintouch::FACT_BIRTHDAY)
            .and_then(|b| b.trim().parse::<Date>().ok())
        else {
            continue;
        };
        let Some(next) = jatayu_core::keepintouch::next_on(born, today, OCCASION_DAYS) else {
            continue;
        };
        let logs = vault
            .logs(&jatayu_core::store::library::LogQuery::for_item(card.id))
            .unwrap_or_default();
        out.push(BriefOccasion {
            name: card.title.clone(),
            what: OccasionKind::Birthday,
            date: Some(next),
            last_contact: jatayu_core::keepintouch::last_catch_up(&logs).map(|l| l.date),
            days_over: 0,
            circle: String::new(),
        });
    }
    out.sort_by_key(|o| o.date);
    if let Ok(due) = vault.people_due(today, tz) {
        for p in due.into_iter().filter(|p| p.days_over > 0).take(MAX_ITEMS / 2) {
            out.push(BriefOccasion {
                name: p.name,
                what: OccasionKind::CatchUp,
                date: None,
                last_contact: p.last_contact,
                days_over: p.days_over,
                circle: p.circle,
            });
        }
    }
    out.truncate(MAX_ITEMS);
    out
}

fn stories(vault: &Vault, now: &Zoned) -> Vec<BriefStory> {
    let since = Timestamp::from_second(now.timestamp().as_second() - 2 * 86_400).ok();
    let Ok(page) = vault.stories(&jatayu_core::store::news::StoryQuery {
        unread_only: true,
        since,
        limit: 200,
        ..Default::default()
    }) else {
        return Vec::new();
    };
    let sources: BTreeMap<_, _> =
        vault.news_sources().unwrap_or_default().into_iter().map(|s| (s.id, s.title)).collect();
    // The best-received first where a source scores its stories, newest
    // otherwise, and no more than two from any one source: a brief's reading
    // list is a sampler, not one site's front page.
    let mut stories = page.stories;
    stories.sort_by_key(|s| {
        (std::cmp::Reverse(s.score.unwrap_or(0)), std::cmp::Reverse(s.published_at))
    });
    let mut per_source: BTreeMap<_, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for s in stories {
        let n = per_source.entry(s.source_id).or_insert(0);
        if *n >= 2 {
            continue;
        }
        *n += 1;
        out.push(BriefStory {
            story_id: s.id,
            title: jatayu_core::hidden::strip_hidden(&s.title).into_owned(),
            source: sources.get(&s.source_id).cloned().unwrap_or_default(),
            url: s.url.clone(),
            published_at: s.published_at,
            summary: truncate_on_char_boundary(
                &plain(&jatayu_core::hidden::strip_hidden(&s.summary)),
                STORY_SUMMARY_CHARS,
            ),
        });
        if out.len() >= MAX_STORIES {
            break;
        }
    }
    out
}

fn purpose_label(vault: &Vault, purpose: Option<jatayu_core::purpose::Purpose>) -> String {
    match purpose {
        None => String::new(),
        Some(jatayu_core::purpose::Purpose::Area { id }) => {
            vault.area(id).map(|a| a.name).unwrap_or_default()
        }
        Some(jatayu_core::purpose::Purpose::Goal { id }) => {
            vault.goal(id).map(|g| g.title).unwrap_or_default()
        }
    }
}

/// The forecast for the day a brief is about, as a brief keeps it: today's
/// conditions and today's day in the morning, tomorrow's day in the evening.
pub fn weather_from(
    report: &jatayu_core::weather::Report,
    kind: BriefKind,
    ahead: Date,
) -> Option<BriefWeather> {
    let wanted = ahead.to_string();
    let day = report.days.iter().find(|d| d.date == wanted).or(match kind {
        BriefKind::Morning | BriefKind::Weekly | BriefKind::Podcast => report.days.first(),
        BriefKind::Evening => report.days.get(1),
    })?;
    let hm = |s: &Option<String>| {
        s.as_deref()
            .and_then(|s| s.split('T').nth(1))
            .map(|t| t.chars().take(5).collect())
            .unwrap_or_default()
    };
    let (now, now_condition) = match (kind, &report.current) {
        (BriefKind::Morning | BriefKind::Weekly, Some(c)) => (c.temperature, c.condition.clone()),
        _ => (None, String::new()),
    };
    Some(BriefWeather {
        place: report.place.split(',').next().unwrap_or(&report.place).trim().to_string(),
        temperature_unit: report.units.temperature.to_string(),
        wind_unit: report.units.wind.to_string(),
        precipitation_unit: report.units.precipitation.to_string(),
        now,
        now_condition,
        condition: day.condition.clone(),
        high: day.high,
        low: day.low,
        rain_chance: day.precipitation_chance,
        rain: day.precipitation,
        wind: day.wind_max,
        gusts: day.wind_gusts_max,
        sunrise: hm(&day.sunrise),
        sunset: hm(&day.sunset),
        outlook: match kind {
            BriefKind::Weekly => report
                .days
                .iter()
                .filter(|d| d.date > wanted)
                .take(7)
                .map(|d| BriefWeatherDay {
                    date: d.date.clone(),
                    condition: d.condition.clone(),
                    high: d.high,
                    low: d.low,
                    rain_chance: d.precipitation_chance,
                })
                .collect(),
            _ => Vec::new(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::at;
    use super::*;
    use jatayu_core::id::{CalendarId, TaskId};
    use jatayu_core::task::Priority;
    use jiff::civil::date;

    #[test]
    fn the_growth_facts_are_in_the_digest_only_when_there_are_some() {
        let mut d = BriefDigest {
            kind: BriefKind::Weekly,
            sections: vec![BriefSection::Growth],
            ..Default::default()
        };
        assert!(!d.to_markdown().contains("One thing to try"));
        d.growth = Some(BriefGrowth {
            note: Some(BriefGrowthNote {
                theme: "concise replies".into(),
                observation: "Your last three replies to Sam ran past 200 words.".into(),
                suggestion: "Try three lines tomorrow.".into(),
                about: "Sam".into(),
            }),
            look_back: None,
            week_theme: Some("Shorter mail".into()),
        });
        let md = d.to_markdown();
        assert!(md.contains("## One thing to try"), "{md}");
        assert!(md.contains("Try three lines tomorrow."), "{md}");
        assert!(md.contains("The week's theme: Shorter mail"), "{md}");
    }

    // ---- the digest ------------------------------------------------------

    #[test]
    fn the_digest_says_what_the_last_brief_was_and_leaves_what_to_do_to_the_prompt() {
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(date(2026, 11, 24)),
            zone: "UTC".into(),
            previous: Some("\"A heavy Monday\" (2026-11-23); its tidbit: Sleep on it.".into()),
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(
            md.contains(
                "The last brief: \"A heavy Monday\" (2026-11-23); its tidbit: Sleep on it."
            ),
            "{md}"
        );
        assert!(!md.contains("do not repeat"), "no instruction inside the fenced digest: {md}");
    }

    #[test]
    fn a_time_sensitive_task_has_its_own_heading_and_is_not_under_due_today() {
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(date(2026, 11, 24)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Tasks],
            time_sensitive: vec!["File taxes: Due in 3 days".into()],
            ..Default::default()
        };
        let md = digest.to_markdown();
        let (own, due) = md.split_once("Tasks due").expect("the due heading");
        assert!(own.contains("Time-sensitive, due within the week"), "{md}");
        assert!(own.contains("- File taxes: Due in 3 days"), "{md}");
        assert!(!due.contains("File taxes"), "not listed under due today: {md}");
        assert!(due.contains("Nothing due."), "{md}");
    }

    #[test]
    fn a_time_sensitive_task_due_today_stays_in_the_digest_but_is_listed_once_in_the_prompt() {
        let task = |title: &str, time_sensitive| BriefTask {
            id: TaskId::new(),
            title: title.into(),
            due: Some(date(2026, 11, 24)),
            due_time: None,
            priority: Priority::None,
            purpose: String::new(),
            estimate_minutes: None,
            time_sensitive,
        };
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(date(2026, 11, 24)),
            ahead: Some(date(2026, 11, 24)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Tasks],
            time_sensitive: vec!["File taxes: Due today".into()],
            due: vec![task("File taxes", true), task("Call Sam", false)],
            overdue: vec![task("Renew passport", true)],
            overdue_count: 1,
            ..Default::default()
        };
        // The interface still draws it, flagged.
        assert!(digest.due[0].time_sensitive && digest.overdue_count == 1);
        let md = digest.to_markdown();
        assert_eq!(md.matches("File taxes").count(), 1, "{md}");
        assert!(md.contains("Call Sam"), "{md}");
        assert!(!md.contains("Renew passport") && !md.contains("Overdue:"), "{md}");
    }

    fn goal(title: &str, notes: &str, horizon: Option<Date>) -> jatayu_core::purpose::Goal {
        let mut goal = jatayu_core::purpose::Goal::new(AreaId::new(), title);
        goal.notes = notes.into();
        goal.horizon = horizon;
        goal
    }

    #[test]
    fn a_goal_line_carries_the_first_line_of_its_notes_and_its_horizon() {
        let book = goal(
            "Ship the book",
            "\n  Tier 1 -- the one that matters this year\nThe rest of the notes.",
            Some(date(2027, 3, 1)),
        );
        assert_eq!(
            goal_line("Work", &book),
            "Ship the book (Work) -- Tier 1 -- the one that matters this year -- by 2027-03-01"
        );
        assert_eq!(goal_line("", &goal("Walk more", "", None)), "Walk more");
        assert_eq!(
            goal_line("Health", &goal("Run a 10k", "", Some(date(2027, 5, 1)))),
            "Run a 10k (Health) -- by 2027-05-01"
        );
        // Long notes are cut at the first line's hundred characters.
        let long = goal("A", &"x".repeat(300), None);
        let line = goal_line("Work", &long);
        assert!(line.chars().count() < 120, "{line}");
        assert!(line.ends_with('\u{2026}'), "{line}");
    }

    #[test]
    fn time_is_said_the_way_a_person_says_it() {
        assert_eq!(hours_said(45), "45 min");
        assert_eq!(hours_said(60), "1 h");
        assert_eq!(hours_said(95), "1.6 h");
        assert_eq!(hours_said(1_860), "31 h");
        assert_eq!(time_said(0, 0), "nothing");
        assert_eq!(time_said(1_860, 2_100), "31 h actual (35 h planned)");
        assert_eq!(time_said(90, 0), "1.5 h actual");
        assert_eq!(time_said(0, 120), "none done (2 h planned)");
    }

    #[test]
    fn the_weekly_fields_and_the_evenings_meeting_notes_are_read_by_the_model_not_drawn() {
        let digest = BriefDigest {
            kind: BriefKind::Weekly,
            day: Some(date(2026, 11, 22)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Review, BriefSection::Goals],
            karma_today: Some(14),
            areas_last_week: vec!["Work: 31 h actual (35 h planned)".into(), "Fun: nothing".into()],
            slipped: vec!["Send the contract (for Ship the book) -- 4 day(s) late".into()],
            goal_progress: vec![
                "Ship the book (Work): last touched 2 days ago; open tasks 2".into(),
            ],
            active_goals: vec!["Ship the book (Work) -- Tier 1 -- by 2027-03-01".into()],
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.contains("## Last seven days"), "{md}");
        assert!(md.contains("Where the time went in those seven days, by area:\n- Work: 31 h"));
        assert!(md.contains("- Fun: nothing\n"));
        assert!(md.contains("Due in those seven days and still open:\n- Send the contract"));
        assert!(md.contains("## Goals and projects\n- Ship the book (Work): last touched"), "{md}");
        assert!(md.contains("Active goals (with the first line of their notes"), "{md}");
        assert!(md.contains("\n- Ship the book (Work) -- Tier 1 -- by 2027-03-01\n"), "{md}");
        // Not said in the evening or the morning, which never fill them.
        let evening = BriefDigest {
            kind: BriefKind::Evening,
            sections: vec![BriefSection::Review],
            meeting_notes: vec!["\"Design sync\" (note note_1)".into()],
            ..Default::default()
        };
        let md = evening.to_markdown();
        assert!(md.contains("## Today, so far"), "{md}");
        assert!(md.contains("Meeting notes finished today (read one with get_note"), "{md}");
        assert!(md.contains("\n- \"Design sync\" (note note_1)"));
        assert!(!md.contains("Where the time went"));
    }

    #[test]
    fn the_podcast_ranks_stories_by_what_matters_to_them_and_repeats_only_the_main_point() {
        let one = instructions(&BriefSpec::new(BriefKind::Podcast), "Sam");
        assert!(one.contains("from what matters most to them -- their work, their goals"), "{one}");
        assert!(one.contains("to what matters least, never source by source"));
        assert!(
            one.contains("Each topic's main point said once plainly and, where it is easy to miss")
        );
        assert!(!one.contains("The thing that matters said once plainly"), "{one}");
        // And what did not fit is a plain fact in the digest, not an instruction.
        let digest = BriefDigest {
            kind: BriefKind::Podcast,
            zone: "UTC".into(),
            podcast: Some(PodcastDigest {
                minutes: 15,
                stories: vec![story("A story", "Blog", "It says things.", ExcerptFrom::Article)],
                left_out: 4,
                ..Default::default()
            }),
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.ends_with("4 more arrived than fit in 15 minutes."), "{md}");
        assert!(!md.contains("not to be mentioned") && !md.contains("are left out"), "{md}");
    }

    fn event(day: Date, from: (i8, i8), to: (i8, i8)) -> BriefEvent {
        BriefEvent {
            id: EventId::new(),
            calendar_id: CalendarId::new(),
            title: "Meeting".into(),
            start: at(day, from.0, from.1),
            end: at(day, to.0, to.1),
            all_day: false,
            location: String::new(),
            color: String::new(),
            calendar: String::new(),
            guests: Vec::new(),
            organizer: String::new(),
            busy: true,
            video: false,
            clash: false,
        }
    }

    #[test]
    fn free_time_is_the_gaps_of_three_quarters_of_an_hour_or_more() {
        let day = date(2026, 11, 21);
        let events = vec![
            event(day, (9, 30), (10, 0)),
            event(day, (10, 15), (12, 0)),
            event(day, (14, 0), (15, 0)),
        ];
        let free = free_stretches(&events, &[], day, &TimeZone::UTC, at(day, 7, 0));
        let spans: Vec<_> = free.iter().map(|f| f.minutes).collect();
        // 08:00-09:30, 12:00-14:00, 15:00-20:00; the quarter hour at 10:00 is not free time.
        assert_eq!(spans, vec![90, 120, 300]);
    }

    #[test]
    fn free_time_today_starts_from_now() {
        let day = date(2026, 11, 21);
        let free = free_stretches(&[], &[], day, &TimeZone::UTC, at(day, 13, 7));
        assert_eq!(free.len(), 1);
        assert_eq!(free[0].start, at(day, 13, 15));
        assert_eq!(free[0].end, at(day, 20, 0));
    }

    #[test]
    fn the_week_ahead_reads_a_line_a_day() {
        let day = date(2026, 11, 23);
        let digest = BriefDigest {
            kind: BriefKind::Weekly,
            day: Some(date(2026, 11, 22)),
            until: Some(date(2026, 11, 29)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Week],
            week: vec![
                week_day(day, &[event(day, (10, 0), (11, 0))], &TimeZone::UTC),
                BriefDay { date: Some(date(2026, 11, 24)), ..Default::default() },
            ],
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(
            md.contains("- Monday 23 November (tomorrow): 1 booked, 1 hour; 10:00 Meeting"),
            "{md}"
        );
        assert!(md.contains("- Tuesday 24 November (in 2 days): nothing on"), "{md}");
    }

    #[test]
    fn the_digest_lists_only_the_sections_asked_for() {
        let day = date(2026, 11, 21);
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(day),
            ahead: Some(day),
            zone: "UTC".into(),
            sections: vec![BriefSection::Schedule],
            events: vec![event(day, (9, 0), (10, 0))],
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.contains("09:00\u{2013}10:00 Meeting"), "{md}");
        assert!(!md.contains("## Mail"));
        assert!(md.contains("Booked: 1 timed, 1 hour in all, 0 of them with other people."));
    }

    /// A night shift from `day` at 19:00 to 07:30 the next morning.
    fn night(day: Date) -> BriefEvent {
        let mut shift = event(day, (19, 0), (20, 0));
        shift.title = "Night shift".into();
        shift.end = at(day.tomorrow().unwrap(), 7, 30);
        shift
    }

    #[test]
    fn a_night_is_one_event_said_as_its_tail_the_next_day_and_not_followed_by_free_time() {
        let (monday, tuesday) = (date(2026, 11, 16), date(2026, 11, 17));
        let free =
            free_stretches(&[night(monday)], &[], tuesday, &TimeZone::UTC, at(monday, 17, 0));
        assert_eq!(free[0].start, at(tuesday, 14, 30), "{free:?}");
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(tuesday),
            ahead: Some(tuesday),
            zone: "UTC".into(),
            sections: vec![BriefSection::Schedule],
            events: vec![night(monday)],
            free,
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.contains("Until 07:30: the end of Night shift, which began yesterday"), "{md}");
        assert!(!md.contains("19:00\u{2013}07:30"), "not a second shift: {md}");
        assert!(!md.contains("Booked:"), "counted on Monday only: {md}");
        assert!(md.contains("are not counted as free"), "{md}");
        let line = week_day(tuesday, &[night(monday)], &TimeZone::UTC);
        assert_eq!((line.meetings, line.minutes), (0, 0));
    }

    fn task_of(title: &str, due: Date) -> BriefTask {
        BriefTask {
            id: TaskId::new(),
            title: title.into(),
            due: Some(due),
            due_time: None,
            priority: Priority::None,
            purpose: String::new(),
            estimate_minutes: None,
            time_sensitive: false,
        }
    }

    #[test]
    fn every_task_says_its_own_day_and_carries_its_notes() {
        let flights = task_of("Book flights", date(2026, 11, 15));
        let scan = task_of("Scan the form", date(2026, 11, 18));
        let digest = BriefDigest {
            kind: BriefKind::Weekly,
            day: Some(date(2026, 11, 15)),
            ahead: Some(date(2026, 11, 15)),
            until: Some(date(2026, 11, 22)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Tasks],
            task_notes: [(flights.id, "Wait for a start date".to_string())].into(),
            due: vec![flights, scan],
            overdue: vec![task_of("Cancel the trial", date(2026, 11, 13))],
            overdue_count: 1,
            due_more: 2,
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.contains("Tasks due from today to Sunday 22 November"), "{md}");
        assert!(md.contains("- Book flights -- due today\n  Note: Wait for a start date"), "{md}");
        assert!(md.contains("- Scan the form -- due Wednesday 18 November, in 3 days"), "{md}");
        assert!(md.contains("and 2 more"), "{md}");
        assert!(md.contains("overdue since Friday 13 November, 2 day(s) late"), "{md}");
    }

    fn thread(with: &str, waiting: MailWaiting, since: Timestamp) -> BriefThread {
        BriefThread {
            thread_id: ThreadId::new(),
            subject: format!("From {with}"),
            with: with.into(),
            waiting,
            since,
        }
    }

    #[test]
    fn what_waits_on_them_is_never_dropped_for_what_does_not() {
        let since = at(date(2026, 11, 13), 9, 0);
        let mut all: Vec<BriefThread> =
            (0..10).map(|n| thread(&format!("Y{n}"), MailWaiting::OnYou, since)).collect();
        all.extend((0..10).map(|n| thread(&format!("T{n}"), MailWaiting::OnThem, since)));
        let (kept, more) = waiting_mail(&all);
        assert_eq!(kept.iter().filter(|t| t.waiting == MailWaiting::OnYou).count(), 10);
        assert_eq!(kept.len(), 10 + MAX_WAITING_ON_THEM);
        assert_eq!(more, 0);
    }

    #[test]
    fn whose_turn_it_is_is_said_in_words_and_an_answer_elsewhere_is_shown() {
        let since = at(date(2026, 11, 13), 9, 0);
        let yours = thread("Dana", MailWaiting::OnYou, since);
        let theirs = thread("Lee", MailWaiting::OnThem, since);
        let closed = thread("Sam", MailWaiting::OnThem, since);
        let later = BriefLaterMail {
            subject: "re the cert".into(),
            at: at(date(2026, 11, 14), 9, 0),
            said: "Rotated it.".into(),
        };
        let facts = |said: &str, later| BriefThreadFacts {
            said: said.into(),
            later,
            times: vec!["Thursday 19 November, 14:00: TAKEN by 12:00-16:00 Site visit".into()],
        };
        let digest = BriefDigest {
            kind: BriefKind::Morning,
            day: Some(date(2026, 11, 16)),
            zone: "UTC".into(),
            sections: vec![BriefSection::Mail],
            mail_facts: [
                (yours.thread_id, facts("Can you confirm?", None)),
                (theirs.thread_id, facts("Is the room free?", None)),
                (closed.thread_id, facts("401s on staging?", Some(later))),
            ]
            .into(),
            mail: vec![yours, theirs, closed],
            ..Default::default()
        };
        let md = digest.to_markdown();
        let (turn, rest) = md.split_once("Replies owed to you").expect("two lists");
        assert!(
            turn.contains("You owe Dana a reply, who wrote Friday 13 November, 3 days ago"),
            "{md}"
        );
        assert!(turn.contains("On your calendar, Thursday 19 November, 14:00: TAKEN"), "{md}");
        assert!(turn.contains("Can you confirm?"), "{md}");
        assert!(rest.contains("Lee owes you a reply: you wrote Friday 13 November"), "{md}");
        let (waiting, settled) = rest.split_once("Probably settled").expect("a third list");
        assert!(!waiting.contains("401s"), "{md}");
        assert!(settled.contains("Sam has written to you since"), "{md}");
    }

    #[test]
    fn a_later_word_is_one_going_the_other_way_in_another_thread() {
        let since = at(date(2026, 11, 13), 9, 0);
        let waiting = thread("Sam", MailWaiting::OnThem, since);
        let word = |from: &str, to: &str, thread, day| Word {
            at: at(date(2026, 11, day), 9, 0),
            from: from.into(),
            to: vec![to.into()],
            thread,
            subject: String::new(),
            message: MailMessageId::new(),
            snippet: String::new(),
        };
        let own: HashSet<String> = ["me@x.example".to_string()].into();
        let others = vec!["sam@x.example".to_string()];
        let same = vec![word("sam@x.example", "me@x.example", waiting.thread_id, 14)];
        assert!(later_word(&same, &waiting, &others, &own).is_none());
        let before = vec![word("sam@x.example", "me@x.example", ThreadId::new(), 12)];
        assert!(later_word(&before, &waiting, &others, &own).is_none());
        let mine = vec![word("me@x.example", "sam@x.example", ThreadId::new(), 14)];
        assert!(later_word(&mine, &waiting, &others, &own).is_none());
        let theirs = vec![word("sam@x.example", "me@x.example", ThreadId::new(), 14)];
        assert!(later_word(&theirs, &waiting, &others, &own).is_some());
    }

    #[test]
    fn a_message_is_quoted_without_what_it_quotes() {
        let text = "Yes, Friday works.\n> Does Friday work?\nOn Thu, Sam wrote:\nold words";
        assert_eq!(own_words(text, &[]), "Yes, Friday works.");
        assert_eq!(own_words("Hello -- sig", &[(6, 12)]), "Hello ");
    }

    #[test]
    fn overlapping_events_are_named_in_a_pair() {
        let day = date(2026, 11, 17);
        let mut a = event(day, (8, 30), (9, 30));
        a.title = "Review".into();
        a.clash = true;
        let mut b = event(day, (9, 0), (9, 45));
        b.title = "Staffing".into();
        b.clash = true;
        assert_eq!(
            overlaps(&[a, b], &TimeZone::UTC),
            vec!["\"Review\" and \"Staffing\" overlap 09:00\u{2013}09:30".to_string()]
        );
    }

    // ---- the daily podcast ----------------------------------------------

    fn story(title: &str, source: &str, excerpt: &str, from: ExcerptFrom) -> PodcastStory {
        PodcastStory {
            story_id: StoryId::new(),
            title: title.into(),
            source: source.into(),
            url: format!("https://example.com/{}", title.replace(' ', "-")),
            published_at: at(date(2026, 11, 21), 18, 0),
            episode: from == ExcerptFrom::Transcript,
            excerpt: excerpt.into(),
            from,
        }
    }

    #[test]
    fn the_podcast_digest_numbers_the_stories_and_says_how_much_of_each_is_known() {
        let digest = BriefDigest {
            kind: BriefKind::Podcast,
            day: Some(date(2026, 11, 22)),
            made_at: Some(at(date(2026, 11, 22), 6, 0)),
            zone: "UTC".into(),
            first_name: "Sam".into(),
            podcast: Some(PodcastDigest {
                minutes: 15,
                words: 2_250,
                since: Some(at(date(2026, 11, 21), 6, 0)),
                stories: vec![
                    story(
                        "The episode",
                        "Acquired",
                        "The guest says margins.",
                        ExcerptFrom::Transcript,
                    ),
                    story("The issue", "Morning Brew", "Markets fell.", ExcerptFrom::Newsletter),
                    story("Just a title", "Hacker News", "", ExcerptFrom::Title),
                ],
                left_out: 3,
                heard_already: 1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let md = digest.to_markdown();
        assert!(md.starts_with("# Daily podcast digest for Sunday 22 November 2026"), "{md}");
        assert!(md.contains("Their first name: Sam"));
        assert!(
            md.contains(
                "## Stories to cover (3), newest first, arrived since Saturday 21 November, 06:00"
            ),
            "{md}"
        );
        assert!(md.contains("1. \"The episode\" -- Acquired"), "{md}");
        assert!(md.contains("written from its whole transcript"), "{md}");
        assert!(md.contains("The guest says margins."));
        assert!(md.contains("2. \"The issue\" -- Morning Brew"));
        assert!(md.contains("a newsletter issue"));
        assert!(md.contains("Known by title alone:\n- \"Just a title\" -- Hacker News"), "{md}");
        assert!(md.contains("3 more arrived than fit in 15 minutes"));
        assert!(md.contains("Already read or heard by them, and so left out: 1."));
        assert!(!md.contains("https://"), "addresses are never put in front of the voice: {md}");
    }
}
