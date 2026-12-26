//! Twelve made-up people, played through the real application.
//!
//! Each has a folder in `data/personas`: who they are, a life (goals,
//! tasks, a calendar, notes), two weeks or more of mail, and a key with the
//! answers. This loads one into a throwaway vault, sets the clock to their
//! first evening or morning, and plays the days forward to their Tuesday, running at each
//! step what the application itself would run: the sorting and the follow-ups,
//! the briefs, the three suggested replies, the drafts it writes unasked,
//! the nudges and the summaries. What came out is written down for
//! `scripts/evals/score.py` to mark. Nothing here says whether an answer is a
//! good one.
//!
//! [`everybody_loads_and_their_days_play_back`] runs with the rest of the tests
//! and asks no model anything. [`play`] asks a real one several hundred
//! questions, so it is ignored: `scripts/evals/README.md` says how to run it.

#[allow(dead_code)]
mod support;

#[path = "evals/people.rs"]
mod people;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jatayu_assistant::brief::DigestMarkdown;
use jatayu_core::brief::BriefKind;
use jatayu_core::id::ThreadId;
use jatayu_core::learning::Learnable;
use jatayu_core::llm::{
    DecisionApi, DecisionConfig, LLMConfig, LLMModelConfig, ModelSettings, ModelSlot,
};
use jatayu_core::mail::Message;
use jatayu_core::mail::compose::{find_signature, quote_start};
use jatayu_core::routine::{Outcome, RoutineRun};
use jatayu_core::store::tasks::TaskQuery;
use jatayu_core::vault::Vault;
use jatayu_core::{Period, TaskSource};
use jatayu_service::mail::{ai, followup, write};
use jatayu_service::{Ctx, learning, scheduler};
use jiff::SignedDuration;
use jiff::civil::DateTime;
use people::World;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tracing::Instrument;

/// What the "Write a nudge" button asks for, word for word
/// (`ui/src/components/mail/MailFollowUpBanner.svelte`).
const NUDGE: &str = "A short, friendly follow-up to my last email, which they have not answered yet. \
    Begin with the thing itself, not with \"following up\" or \"just bumping this\". Say again in a \
    few words what I asked them for, so they can answer without scrolling back, and by when if I \
    gave a day that is still to come; if that day has passed, ask when I can have it. One or two \
    sentences. Do not ask whether they saw it or have had a chance to look at it, and do not \
    apologise for writing.";

/// Past the minute every one of the mail passes' budgets refills in.
const TICK: SignedDuration = SignedDuration::from_secs(61);

/// The most ticks a moment is given to be sorted through. Newsletters are asked
/// about again on every one of them while the clock says November 2026, before
/// the day Promotions began (`PROMOTIONS_SINCE`), so "nothing left to ask" never
/// comes by itself.
const MOST_TICKS: usize = 14;

// ---- which models, and where the answers go ---------------------------------

struct Setup {
    models: ModelSettings,
    key: Option<String>,
    decision_key: String,
    out: PathBuf,
    /// Nothing but the briefs, and the sorting they stand on.
    only_briefs: bool,
}

impl Setup {
    fn from_env() -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let chat = var("JATAYU_EVAL_CHAT")
            .expect("JATAYU_EVAL_CHAT: the OpenAI-compatible endpoint to ask, ending in /v1");
        let medium = var("JATAYU_EVAL_MEDIUM").unwrap_or_else(|| "medium".into());
        let mut models = ModelSettings::default();
        models.medium.connection.base_url = Some(chat);
        let card = |model: String| LLMConfig {
            connection: models.medium.connection.clone(),
            model: LLMModelConfig {
                model,
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
            },
        };
        let small = card(var("JATAYU_EVAL_SMALL").unwrap_or_else(|| "small".into()));
        let large = card(var("JATAYU_EVAL_LARGE").unwrap_or_else(|| "large".into()));
        models.medium = card(medium);
        models.small = Some(small);
        models.large = Some(large);
        // Without a decision model the Small one sorts, as it does for anybody
        // who has not set one up.
        models.decision = var("JATAYU_EVAL_DECISION").map(|url| DecisionConfig {
            api: DecisionApi::TypeSafe,
            url: Some(url),
            model: var("JATAYU_EVAL_DECISION_MODEL")
                .unwrap_or_else(|| DecisionApi::TypeSafe.default_model().into()),
        });
        Setup {
            models,
            key: var("JATAYU_EVAL_KEY"),
            decision_key: var("JATAYU_EVAL_DECISION_KEY").unwrap_or_else(|| "none".into()),
            out: var("JATAYU_EVAL_OUT").expect("JATAYU_EVAL_OUT: a folder for the answers").into(),
            only_briefs: var("JATAYU_EVAL_ONLY").is_some_and(|only| only == "briefs"),
        }
    }

    fn world(&self, slug: &str) -> World {
        World::new(slug, &self.models, |vault| {
            if let Some(key) = &self.key {
                vault.set_model_key(ModelSlot::Medium, key).unwrap();
            }
            if self.models.decision.is_some() {
                vault.set_model_key(ModelSlot::Decision, &self.decision_key).unwrap();
            }
        })
    }
}

// ---- the run ----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "asks a real model several hundred questions: scripts/evals/README.md"]
async fn play() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(std::io::stderr)
        .try_init();
    let setup = Arc::new(Setup::from_env());
    std::fs::create_dir_all(&setup.out).unwrap();
    let wanted = std::env::var("JATAYU_EVAL_PEOPLE").unwrap_or_default();
    let mut people: Vec<String> =
        wanted.split([',', ' ']).filter(|s| !s.is_empty()).map(String::from).collect();
    if people.is_empty() {
        people = people::everybody();
    }
    let at_once = std::env::var("JATAYU_EVAL_AT_ONCE").ok().and_then(|n| n.parse().ok());
    let gate = Arc::new(Semaphore::new(at_once.unwrap_or(3)));
    let mut runs = JoinSet::new();
    for slug in people {
        let (setup, gate) = (setup.clone(), gate.clone());
        runs.spawn(async move {
            let _turn = gate.acquire_owned().await.unwrap();
            let started = Instant::now();
            println!("{slug}: started");
            let who = tracing::warn_span!("of", %slug);
            let result = one_person(&setup, &slug).instrument(who).await;
            let path = setup.out.join(format!("{slug}.json"));
            std::fs::write(&path, serde_json::to_string_pretty(&result).unwrap()).unwrap();
            println!("{slug}: {}s, {}", started.elapsed().as_secs(), path.display());
        });
    }
    let mut failed = Vec::new();
    while let Some(done) = runs.join_next().await {
        if let Err(e) = done {
            failed.push(e.to_string());
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The evening before their days off, their Sunday, their Monday evening, their Tuesday and
/// for some a hard day after it, and what the application made of each.
async fn one_person(setup: &Setup, slug: &str) -> Value {
    let mut world = setup.world(slug);
    let days = world.person.moments;
    let mut briefs = serde_json::Map::new();
    let mut passes = serde_json::Map::new();
    let mut moments = vec![
        ("weekend", BriefKind::Evening, days.weekend),
        ("weekly", BriefKind::Weekly, days.weekly),
        ("evening", BriefKind::Evening, days.evening),
        ("morning", BriefKind::Morning, days.now),
    ];
    // Each has to come after the one before it.
    moments.sort_by_key(|(_, _, at)| *at);
    for (name, kind, at) in moments {
        at_the(&mut world, name, kind, at, &mut briefs, &mut passes).await;
    }
    if setup.only_briefs {
        if let Some(at) = days.quiet {
            at_the(&mut world, "quiet", BriefKind::Morning, at, &mut briefs, &mut passes).await;
        }
        return json!({
            "slug": slug,
            "models": models(setup),
            "briefs": briefs,
            "passes": passes,
        });
    }

    // The rest is as it stands on the Tuesday. The passes have moved the clock
    // on a little, and everything here has to come after them.
    let mut now = world.at(days.now) + SignedDuration::from_mins(20);
    world.clock.set(now);
    world.calendars_are_fresh(now);
    let threads = threads(&world).await;
    let from_mail = tasks_from_mail(&world);
    let waiting: Vec<String> = followup::follow_ups(&world.svc, None)
        .await
        .map(|list| list.iter().filter_map(|t| name_of(&world, t.id)).collect())
        .unwrap_or_default();
    let learned = learned_replies(&world).await;
    let replies = replies(&world).await;
    let nudges = nudges(&world).await;
    let summaries = summaries(&world).await;
    now += SignedDuration::from_mins(5);
    let drafts = drafts(&world, now).await;
    // Last: it is days after everything above.
    if let Some(at) = days.quiet {
        at_the(&mut world, "quiet", BriefKind::Morning, at, &mut briefs, &mut passes).await;
    }

    json!({
        "slug": slug,
        "models": models(setup),
        "briefs": briefs,
        "passes": passes,
        "threads": threads,
        "tasks_from_mail": from_mail,
        "follow_ups": waiting,
        "learned": learned,
        "replies": replies,
        "nudges": nudges,
        "summaries": summaries,
        "drafts": drafts,
    })
}

fn models(setup: &Setup) -> Value {
    json!({
        "small": setup.models.small.as_ref().map(|c| &c.model.model),
        "medium": setup.models.medium.model.model,
        "large": setup.models.large.as_ref().map(|c| &c.model.model),
        "decision": setup.models.decision.as_ref().map(|d| &d.model),
    })
}

/// Bring the world to `at`, sort what came, and write the brief due then.
async fn at_the(
    world: &mut World,
    name: &str,
    kind: BriefKind,
    at: DateTime,
    briefs: &mut serde_json::Map<String, Value>,
    passes: &mut serde_json::Map<String, Value>,
) {
    world.advance(at);
    passes.insert(name.into(), sort_through(world).await);
    // Back to the minute the brief is due, after the minutes the passes took.
    world.clock.set(world.at(at));
    briefs.insert(name.into(), brief(world, kind).await);
}

fn name_of(world: &World, id: ThreadId) -> Option<String> {
    world.threads.iter().find(|(_, t)| **t == id).map(|(name, _)| name.clone())
}

fn newest(world: &World, id: ThreadId) -> Message {
    let (_, messages) = world.vault.thread(id).unwrap();
    messages.into_iter().max_by_key(|m| m.date).unwrap()
}

/// The mail passes, a tick a minute, until one after another changes nothing:
/// sorting, who is waited for, and the deadlines, in the order the application
/// runs them.
async fn sort_through(world: &World) -> Value {
    let marks = || -> Vec<String> {
        world
            .threads
            .values()
            .map(|id| {
                let (t, _) = world.vault.thread(*id).unwrap();
                format!(
                    "{:?} {:?} {:?} {:?} {:?} {:?}",
                    t.category,
                    t.sorted_as.map(|s| s.category),
                    t.ai_sorted.map(|m| m.message_count),
                    t.follow_up_asked.map(|m| m.message),
                    t.follow_up.map(|f| f.message),
                    t.deadline_asked.map(|m| m.message),
                )
            })
            .collect()
    };
    let mut at = jatayu_service::Service::now(&world.svc);
    let started = Instant::now();
    let (mut ticks, mut idle, mut before) = (0, 0, marks());
    while idle < 2 && ticks < MOST_TICKS {
        ai::categorize_tick(&world.svc).await;
        at += TICK;
        world.clock.set(at);
        ticks += 1;
        let after = marks();
        idle = if after == before { idle + 1 } else { 0 };
        before = after;
    }
    json!({ "ticks": ticks, "settled": idle >= 2, "seconds": started.elapsed().as_secs() })
}

/// One brief, queued as the Run button queues it.
async fn brief(world: &World, kind: BriefKind) -> Value {
    let vault = &world.vault;
    // Off: it is due when it is asked for, and never by the machine's clock.
    let routine = vault.set_brief(kind, false).unwrap();
    let run = RoutineRun::new(&routine, None);
    vault.save_run(&run).unwrap();
    let started = Instant::now();
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let turning = tokio::spawn(scheduler::run(world.svc.clone(), stopped));
    scheduler::wake(&world.svc);
    // Only the queued run is carried out: a wake does no sweeps, and the
    // scheduler's first whole tick is a minute off.
    while vault.run(run.id).unwrap().outcome == Outcome::Queued {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    stop.send(true).unwrap();
    turning.await.unwrap();
    let done = vault.run(run.id).unwrap();
    let mut out = json!({
        "outcome": format!("{:?}", done.outcome),
        "reason": done.reason,
        "steps": done.steps,
        "seconds": started.elapsed().as_secs_f64(),
    });
    if let Some(brief) = &done.brief {
        out["headline"] = json!(brief.headline);
        out["markdown"] = json!(brief.markdown());
        out["spoken"] = json!(brief.spoken);
        out["parts"] = serde_json::to_value(&brief.parts).unwrap();
        out["digest"] = json!(digest_sent(vault, &done, &brief.digest.to_markdown()));
        out["plans"] = json!(plans(world, brief.day));
    }
    out
}

/// The digest as the model was given it. The one kept with a brief leaves out what
/// each mail says, and a reader handed that one marks a brief down for knowing it.
fn digest_sent(vault: &Vault, run: &RoutineRun, kept: &str) -> String {
    let title = kept.lines().next().unwrap_or_default();
    let messages = run.conversation_id.and_then(|id| vault.messages(id).ok()).unwrap_or_default();
    let asked = messages.iter().map(|m| &m.content).find(|text| text.contains(title));
    match asked {
        Some(text) if !title.is_empty() => text[text.find(title).unwrap()..].to_string(),
        _ => panic!("the brief's conversation does not hold its digest: {title}"),
    }
}

/// The plans the brief was written with. A kept digest leaves them out, and
/// without them a line taken from one looks made up.
fn plans(world: &World, day: jiff::civil::Date) -> String {
    let days =
        [day, day.tomorrow().unwrap(), day.checked_add(SignedDuration::from_hours(96)).unwrap()];
    let mut out = Vec::new();
    for period in [Period::Quarter, Period::Month, Period::Week, Period::Day] {
        for day in days {
            let Some(entry) = world.vault.period_plan(period, day).unwrap() else { continue };
            let Some(plan) = entry.plan.as_ref().filter(|plan| plan.agreed.is_some()) else {
                continue;
            };
            out.push(format!("The {period:?} from {}:\n{}", plan.starts, entry.body.to_markdown()));
        }
    }
    out.dedup();
    out.join("\n\n")
}

/// What each conversation was taken for.
async fn threads(world: &World) -> Value {
    let inbox = world.waiting_in_the_inbox();
    let mut out = BTreeMap::new();
    for (name, id) in &world.threads {
        let (thread, _) = world.vault.thread(*id).unwrap();
        let mut line = json!({
            "starting": world.starting.get(name),
            "category": thread.category.map(|c| format!("{c:?}")),
            "sorted_as": thread.sorted_as.as_ref().map(|s| &s.category),
            "sorted_by": thread.sorted_as.as_ref().map(|s| format!("{:?}", s.by)),
            "sure": thread.sorted_as.as_ref().and_then(|s| s.probability),
            "follow_up": thread.follow_up.as_ref().map(|f| format!("{:?}", f.kind)),
            "follow_up_asked": thread.follow_up_asked.is_some(),
            "deadline_asked": thread.deadline_asked.is_some(),
        });
        // What decides whether the three replies are offered when it is opened.
        if inbox.contains(name) {
            line["offers_replies"] = match write::needs_reply(&world.svc, *id).await {
                Ok(needed) => json!(needed),
                Err(e) => json!(e.message),
            };
        }
        out.insert(name.clone(), line);
    }
    json!(out)
}

/// The tasks the deadline pass made, with the conversation each came from.
fn tasks_from_mail(world: &World) -> Value {
    let tasks = world.vault.tasks(&TaskQuery::default()).unwrap();
    let made: Vec<Value> = tasks
        .iter()
        .filter_map(|task| match &task.source {
            Some(TaskSource::Mail { thread_id, .. }) => Some(json!({
                "thread": name_of(world, *thread_id),
                "title": task.title,
                "date": task.due_date.map(|d| d.to_string()),
                "time": task.due_time.map(|t| t.strftime("%H:%M").to_string()),
                "notes": task.notes,
            })),
            _ => None,
        })
        .collect();
    json!(made)
}

/// A look at what they sent, and what it came to told at once, so that the
/// replies below are written with it.
async fn learned_replies(world: &World) -> Value {
    if let Err(e) = learning::learn_now(&world.svc, Learnable::MailReplies).await {
        return json!({ "error": e.message });
    }
    let now = jatayu_service::Service::now(&world.svc);
    world
        .vault
        .change_learned(Learnable::MailReplies, |l| {
            if let Some(made_at) = l.waiting.as_ref().map(|w| w.made_at) {
                l.tell(made_at, now);
            }
            Ok(())
        })
        .unwrap();
    // Saving Mail writing lets go of replies written ahead without it.
    let writing = world.vault.mail_writing().unwrap();
    world.svc.call(Ctx::local(), "save_mail_writing", json!({ "writing": writing })).await.unwrap();
    let section = world.vault.learned_section(Learnable::MailReplies);
    let read = world.vault.learning_cases(Learnable::MailReplies, None).unwrap().len();
    json!({ "notes": section.render(false).unwrap_or_default(), "read": read })
}

/// The three replies offered for each conversation somebody waits on.
async fn replies(world: &World) -> Value {
    let asks = world.cases.replies.iter().filter_map(|case| {
        let id = *world.threads.get(&case.thread)?;
        let svc = world.svc.clone();
        Some((case.thread.clone(), async move {
            let started = Instant::now();
            let answer = write::suggest_replies(&svc, id).await;
            let seconds = started.elapsed().as_secs_f64();
            match answer {
                Ok(list) => json!({
                    "options": list.iter()
                        .map(|o| json!({ "label": o.label, "text": o.body_text }))
                        .collect::<Vec<_>>(),
                    "seconds": seconds,
                }),
                Err(e) => json!({ "error": e.message, "seconds": seconds }),
            }
        }))
    });
    a_few_at_once(asks.collect()).await
}

/// What "Write a nudge" writes for each conversation they are waiting on.
async fn nudges(world: &World) -> Value {
    let asks = world.cases.nudges.iter().filter_map(|case| {
        let id = *world.threads.get(&case.thread)?;
        let newest = newest(world, id);
        let svc = world.svc.clone();
        Some((case.thread.clone(), async move {
            let started = Instant::now();
            let answer = write::draft_with_ai(
                &svc,
                newest.account_id,
                Some(newest.id),
                NUDGE.into(),
                None,
                None,
                false,
                Vec::new(),
            )
            .await;
            let seconds = started.elapsed().as_secs_f64();
            match answer {
                Ok(written) => json!({ "text": written.body_text, "seconds": seconds }),
                Err(e) => json!({ "error": e.message, "seconds": seconds }),
            }
        }))
    });
    a_few_at_once(asks.collect()).await
}

/// The summaries of their longest conversations.
async fn summaries(world: &World) -> Value {
    let mut long: Vec<(usize, String, ThreadId)> = world
        .threads
        .iter()
        .map(|(name, id)| (world.vault.thread(*id).unwrap().1.len(), name.clone(), *id))
        .filter(|(count, _, _)| *count >= 4)
        .collect();
    long.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let asks = long.into_iter().take(3).map(|(_, name, id)| {
        let svc = world.svc.clone();
        (name, async move {
            match ai::summarize_thread(&svc, id).await {
                Ok(text) => json!({ "text": text }),
                Err(e) => json!({ "error": e.message }),
            }
        })
    });
    a_few_at_once(asks.collect()).await
}

/// The drafts written before anybody asked, by conversation: the words alone,
/// without the signature and the quote.
async fn drafts(world: &World, mut at: jiff::Timestamp) -> Value {
    let all = || -> BTreeMap<String, String> {
        world
            .mailers
            .values()
            .flat_map(|mailer| world.vault.drafts(mailer.account.id).unwrap())
            .filter_map(|draft| {
                let answered = world.vault.mail_message(draft.in_reply_to?).ok()?;
                Some((name_of(world, answered.thread_id)?, words(&draft.body_html)))
            })
            .collect()
    };
    let asked = || -> usize {
        world
            .threads
            .values()
            .filter(|id| world.vault.thread(**id).unwrap().0.ai_auto_draft_asked_at_count.is_some())
            .count()
    };
    let (mut idle, mut before) = (0, 0);
    for _ in 0..MOST_TICKS {
        world.clock.set(at);
        ai::auto_draft_tick(&world.svc).await;
        at += TICK;
        let after = asked();
        idle = if after == before { idle + 1 } else { 0 };
        before = after;
        if idle >= 2 {
            break;
        }
    }
    let considered: Vec<String> = world
        .threads
        .iter()
        .filter(|(_, id)| {
            world.vault.thread(**id).unwrap().0.ai_auto_draft_asked_at_count.is_some()
        })
        .map(|(name, _)| name.clone())
        .collect();
    json!({ "written": all(), "considered": considered })
}

/// A draft's own words.
fn words(html: &str) -> String {
    let own = quote_start(html).map_or(html, |at| &html[..at]);
    let own = match find_signature(own) {
        Some(signature) => own.replacen(signature, "", 1),
        None => own.to_string(),
    };
    jatayu_mail::text::without_link_markers(&jatayu_mail::text::html_to_text(&own)).trim().into()
}

/// Run these three at a time, and give back each one's answer under its name.
async fn a_few_at_once<F>(asks: Vec<(String, F)>) -> Value
where
    F: Future<Output = Value> + Send + 'static,
{
    let gate = Arc::new(Semaphore::new(3));
    let mut running = JoinSet::new();
    for (name, ask) in asks {
        let gate = gate.clone();
        running.spawn(async move {
            let _turn = gate.acquire_owned().await.unwrap();
            (name, ask.await)
        });
    }
    let mut out = serde_json::Map::new();
    while let Some(done) = running.join_next().await {
        let (name, answer) = done.unwrap();
        out.insert(name, answer);
    }
    Value::Object(out)
}

// ---- without a model --------------------------------------------------------

/// Every folder loads, and by their Tuesday every message in it has arrived.
/// What `scripts/evals/check.py` cannot see: that the application takes them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_loads_and_their_days_play_back() {
    let everybody = people::everybody();
    assert_eq!(everybody.len(), 12, "{everybody:?}");
    for slug in everybody {
        let mut world = World::new(&slug, &ModelSettings::default(), |_| {});
        let days = world.person.moments;
        assert!(days.weekend < days.evening, "{slug}: the weekend comes before their Monday");
        world.advance(days.weekend.min(days.weekly));
        world.advance(days.weekend.max(days.weekly));
        let (all, by_sunday) = world.counts();
        assert!(by_sunday > 0 && by_sunday < all, "{slug}: {by_sunday} of {all} by Sunday");
        world.advance(days.evening);
        world.advance(days.now);
        let (all, by_tuesday) = world.counts();
        assert_eq!(by_tuesday, all, "{slug}: mail dated after their Tuesday");

        for case in world.cases.replies.iter() {
            assert!(
                world.waiting_in_the_inbox().contains(&case.thread),
                "{slug}: {} is not waiting on them",
                case.thread
            );
        }
        for case in world.cases.nudges.iter() {
            let newest = newest(&world, world.threads[&case.thread]);
            assert!(
                world.mailers.values().any(|m| m.account.id == newest.account_id
                    && (m.account.address == newest.from.email
                        || m.account.identities.iter().any(|i| i.address == newest.from.email))),
                "{slug}: {} does not end with their own mail",
                case.thread
            );
        }
    }
}
