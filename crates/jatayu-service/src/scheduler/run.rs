//! One run of a routine, from the row to the notification: queued, abandoned,
//! carried out, skipped and stamped.

use super::announce::{Rendering, announce, has_script_to_say, is_news, render_podcast};
use super::dream::{is_daytime_run, run_dream, skip_dream};
use super::waiting::{WaitClock, desk_for, may_wait, reach_for, run_within_budget};
use crate::agent::aftermath::change_for;
use crate::agent::{AgentEvent, Turn};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use jatayu_assistant::tools::{Drafting, MailChange, mail_change};
use jatayu_core::agent::{Message, Role};
use jatayu_core::brief::{BriefDigest, BriefKind, BriefSpec};
use jatayu_core::routine::{Outcome, Routine, RoutineRun};
use jatayu_core::store::routines::RunQuery;
use jatayu_core::{Conversation, RoutineRunId, Vault};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Longest one run may take before it is abandoned.
///
/// Fifteen minutes, the number `RemoteClient` already uses for a streamed
/// turn. Long enough for a real multi-step job on a slow endpoint, and short
/// enough that a wedged provider does not hold the loop until the process
/// ends.
pub(super) const RUN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Longest any run may take, counting the time it spent waiting on its
/// person's answers -- which [`RUN_TIMEOUT`] does not. Each question waits at
/// most half an hour and a run asks few, so this is only ever reached by a run
/// that has gone wrong.
pub(super) const RUN_CEILING: Duration = Duration::from_secs(2 * 60 * 60);

/// Close the runs a previous process left `Running`.
///
/// The app was quit mid-run, the machine slept, the vault was switched. Such
/// a run cannot be resumed -- the turn it belonged to is gone -- and it must
/// not sit on the app bar looking like one that is about to finish. So it is
/// closed as failed, saying so.
///
/// The claim is the whole test, and it is reliable in the direction that
/// matters: a run this process is carrying out is inside `resume`, which has
/// not returned, so `tick` cannot be here looking at it.
///
/// The whole sweep is one trip to the blocking pool rather than one per row:
/// nothing in it awaits anything, and the changes are raised after it.
pub(super) async fn sweep_abandoned(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    running: Vec<RoutineRun>,
) {
    if running.is_empty() {
        return;
    }
    let abandoned = blocking({
        let vault = vault.clone();
        let service = service.clone();
        move || {
            let mut ids = Vec::new();
            for mut run in running {
                if service.claims_run(&run.id.to_string()) {
                    continue;
                }
                run.fail("it was still running when the application stopped");
                let _ = vault.save_run(&run);
                if let (Some(slot), Ok(routine)) = (run.slot, vault.routine(run.routine_id)) {
                    stamp(&vault, &routine, slot);
                }
                ids.push(run.id);
            }
            Ok(ids)
        }
    })
    .await
    .unwrap_or_default();
    for id in abandoned {
        service.events().changed(run_change(id));
    }
}

/// Carry out whatever somebody asked for by hand. Queued rather than executed
/// in the command, so that "run now" is answered immediately and the work
/// still happens one at a time.
pub(super) async fn carry_out_queued(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    queued: Vec<RoutineRun>,
) {
    for run in queued {
        // Already being carried out beside the tick, and not started yet.
        if service.claims_run(&run.id.to_string()) {
            continue;
        }
        let routine_id = run.routine_id;
        let run_id = run.id;
        // The lookup and, on failure, the delete are the same trip: both are
        // about deciding whether this straggler still has a routine to run.
        let routine = blocking({
            let vault = vault.clone();
            move || {
                Ok(match vault.routine(routine_id) {
                    Ok(routine) => Some(routine),
                    // Its routine was deleted between the asking and now.
                    // The cascade normally takes the runs with it; this one
                    // is a straggler.
                    Err(_) => {
                        let _ = vault.delete_run(run_id);
                        None
                    }
                })
            }
        })
        .await
        .unwrap_or(None);
        let Some(routine) = routine else { continue };
        // A dream asked for by hand is still a dream: the same digest, the
        // same drafting turn, the same bookkeeping. Run as an ordinary turn it
        // would have been handed an empty prompt and the whole catalogue
        // with nothing held back.
        if let Some(scope) = routine.kind.dream_scope() {
            run_dream(service, vault, &routine, None, scope, Some(run)).await;
            continue;
        }
        // A brief likewise: its digest, its read-only turn, and its answer
        // kept on the run.
        if let Some(spec) = routine.kind.brief().cloned() {
            run_brief(service, vault, &routine, None, spec, Some(run)).await;
            continue;
        }
        let prompt = routine.instructions.clone();
        let hold = Some(routine.id);
        carry_out(service, vault, &routine, run, prompt, hold, Mode::Routine).await;
    }
}

/// Everything about one run, from the row to the notification.
pub(super) async fn execute(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    routine: &Routine,
    slot: Option<jiff::Timestamp>,
) {
    if let Some(scope) = routine.kind.dream_scope() {
        run_dream(service, vault, routine, slot, scope, None).await;
        return;
    }
    if let Some(spec) = routine.kind.brief().cloned() {
        run_brief(service, vault, routine, slot, spec, None).await;
        return;
    }
    let saved = blocking({
        let vault = vault.clone();
        let routine = routine.clone();
        move || {
            let run = RoutineRun::new(&routine, slot);
            vault.save_run(&run)?;
            Ok(run)
        }
    })
    .await;
    let Ok(run) = saved else { return };
    let prompt = routine.instructions.clone();
    carry_out(service, vault, routine, run, prompt, Some(routine.id), Mode::Routine).await;
}

/// Carry out a person's routine's run, whose row is already saved: here, in
/// the tick, or beside it when it may wait on its person's answer.
///
/// A detached run is claimed before this returns, so the rest of this tick --
/// the queued sweep in particular -- cannot take it up a second time; `hold`
/// keeps its routine out of the next ticks until it ends.
pub(super) async fn carry_out(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    routine: &Routine,
    run: RoutineRun,
    prompt: String,
    hold: Option<jatayu_core::RoutineId>,
    mode: Mode,
) {
    if !may_wait(service, routine) {
        // In the tick. A podcast's audio takes minutes, and everything else
        // the scheduler does would wait for it, so it is made beside the tick,
        // with the routine held in flight until it is done.
        if let Some(rendering) = resume(service, vault, routine, run, prompt, mode).await {
            let (svc, vault, routine) = (service.clone(), vault.clone(), routine.clone());
            service.detach_run(hold, async move {
                render_podcast(&svc, &vault, &routine, rendering).await;
            });
        }
        return;
    }
    let claim = service.claim_run(run.id.to_string());
    let (svc, vault, routine) = (service.clone(), vault.clone(), routine.clone());
    service.detach_run(hold, async move {
        let _claim = claim;
        // Already beside the tick, and held in flight until this task ends:
        // the audio is made here, not in a task of its own, whose hold the end
        // of this one would take away.
        if let Some(rendering) = resume(&svc, &vault, &routine, run, prompt, mode).await {
            render_podcast(&svc, &vault, &routine, rendering).await;
        }
    });
}

/// What kind of run [`resume`] is carrying out, beyond the routine itself.
pub(super) enum Mode {
    /// A person's routine: the whole catalogue, the result delivered.
    Routine,
    /// A dream: everything it writes becomes a proposal, bar the few writes
    /// its `Drafting::direct` names, and nothing is delivered. The nightly
    /// dream's runs plan the person's day besides (see `Drafting::pass`). See
    /// `docs/plans/dreaming.md`.
    Dream(Drafting),
    /// A brief: a read-only turn, and its answer taken apart and kept on the
    /// run before it is delivered. Carries the digest it was written from.
    /// See `docs/plans/briefs.md`.
    Brief(Box<BriefDigest>),
}

/// Everything about a brief's run: the digest, the prompt, and the read-only
/// turn, which [`resume`] finishes by keeping the brief on the run. Ordinary
/// routines never reach this function.
///
/// `queued` is the row "run now" already wrote, when that is how this brief
/// was asked for. A skip then closes that row rather than writing a second.
async fn run_brief(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    routine: &Routine,
    slot: Option<jiff::Timestamp>,
    spec: BriefSpec,
    queued: Option<RoutineRun>,
) {
    let settings = blocking({
        let vault = vault.clone();
        move || Ok(vault.agent_settings().unwrap_or_default())
    })
    .await
    .unwrap_or_default();
    let now = settings.at(service.now());
    let tier = routine.model.unwrap_or(jatayu_core::llm::ModelTier::Medium);
    // Whether there is a model to write it before anything is gathered: the
    // forecast leaves the machine, and is not worth asking for a brief that
    // cannot be written. Skipped with the same reason `resume` would give.
    let unusable = blocking({
        let vault = vault.clone();
        move || Ok(vault.agent_credentials(tier).map(|_| ()).map_err(|e| e.to_string()))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    if let Err(reason) = unusable {
        match queued {
            Some(run) => skip_queued(service, vault, run, &reason).await,
            None => skip_dream(service, vault, routine, slot, &reason).await,
        }
        return;
    }
    // On a day the weekly brief runs, it covers the day as well as the week,
    // so the morning brief steps aside rather than say the same day twice --
    // unless the weekly brief has already failed or been skipped today, when
    // the morning brief is the only one the day will get. Only a scheduled
    // one: "make one now" is somebody asking for it.
    if spec.brief == BriefKind::Morning && queued.is_none() {
        let today = now.date();
        let zone = now.time_zone().clone();
        let weekly = blocking({
            let vault = vault.clone();
            move || {
                let Some(weekly) = vault.brief_routine(BriefKind::Weekly)? else {
                    return Ok(false);
                };
                if !weekly.runs_on(today) {
                    return Ok(false);
                }
                let runs = vault.runs(&RunQuery {
                    routine_id: Some(weekly.id),
                    limit: Some(5),
                    ..Default::default()
                })?;
                let let_down = runs.iter().any(|r| {
                    r.started_at.to_zoned(zone.clone()).date() == today
                        && matches!(r.outcome, Outcome::Failed | Outcome::Skipped)
                });
                Ok(!let_down)
            }
        })
        .await
        .unwrap_or(false);
        if weekly {
            skip_dream(service, vault, routine, slot, "today’s weekly brief covers the day").await;
            return;
        }
    }
    let ahead = match spec.brief {
        BriefKind::Morning | BriefKind::Weekly | BriefKind::Podcast => now.date(),
        BriefKind::Evening => now.date().tomorrow().unwrap_or(now.date()),
    };
    let extras = crate::brief::extras(service, vault, &spec, tier, ahead).await;
    let digest = blocking({
        let vault = vault.clone();
        let spec = spec.clone();
        let now = now.clone();
        move || Ok(jatayu_assistant::brief::digest(&vault, &spec, &now, extras)?)
    })
    .await;
    let Ok(mut digest) = digest else {
        let reason = "could not gather what the brief is written from";
        match queued {
            Some(run) => skip_queued(service, vault, run, reason).await,
            None => skip_dream(service, vault, routine, slot, reason).await,
        }
        return;
    };

    // A podcast with nothing to tell is not made: the model would be asked
    // to write a quarter of an hour about nothing, and the person to listen
    // to it. Said in the log, as every other brief that does not happen is.
    if spec.brief == BriefKind::Podcast
        && digest.podcast.as_ref().is_none_or(|p| p.stories.is_empty())
    {
        // No podcast at all is the Feed switched off, which the gaps say.
        let reason = if digest.podcast.is_none() && !digest.gaps.is_empty() {
            digest.gaps.join("; ")
        } else if digest.gaps.is_empty() {
            "nothing new has arrived in the Feed since the last daily podcast".to_string()
        } else {
            format!(
                "nothing new has arrived in the Feed since the last daily podcast ({})",
                digest.gaps.join("; ")
            )
        };
        match queued {
            Some(run) => skip_queued(service, vault, run, &reason).await,
            None => skip_dream(service, vault, routine, slot, &reason).await,
        }
        return;
    }

    // Before the row is written: a queued row nobody holds is started again.
    let asker = crate::practice::Models::of(vault);
    crate::brief::elsewhere::look(&service.hub(), vault, &asker, tier, &mut digest).await;

    let saved = match queued {
        Some(run) => Ok(run),
        None => {
            blocking({
                let vault = vault.clone();
                let routine = routine.clone();
                move || {
                    let run = RoutineRun::new(&routine, slot);
                    vault.save_run(&run)?;
                    Ok(run)
                }
            })
            .await
        }
    };
    let Ok(run) = saved else { return };
    let prompt = crate::brief::prompt(&spec, &routine.instructions, &digest);
    let mode = Mode::Brief(Box::new(digest));
    carry_out(service, vault, routine, run, prompt, Some(routine.id), mode).await;
}

/// Close a dream somebody queued by hand as skipped, with the reason. The
/// row already exists, so it is this one that says why -- not a second.
pub(super) async fn skip_queued(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    mut run: RoutineRun,
    reason: &str,
) {
    run.outcome = Outcome::Skipped;
    run.reason = reason.to_string();
    run.finished_at = Some(service.now());
    run.seen = true;
    save_run(vault, &run).await;
    service.events().changed(run_change(run.id));
}

/// The reason to give for a run that stopped because the person's share of
/// the server's models is used up, if that is what `error` says.
///
/// The refusal reaches here as a turn's error: rig puts the HTTP client's
/// error into the turn as text, and the turn gives it the quota code when it
/// reads it (see `agent::turn`), keeping the sentence. Either the code or the
/// meter's own mark in the text is enough to know it, and the sentence is
/// the reason.
fn quota_pause(error: &crate::error::CommandError) -> Option<String> {
    error.is_quota().then(|| {
        let said = jatayu_core::usage::plain_from_text(&error.message).unwrap_or(&error.message);
        said.trim().to_string()
    })
}

/// Carry a `Running` row through to an outcome.
///
/// Split from [`execute`] so that a run somebody queued by hand and a run the
/// clock started go down exactly the same path -- including the sweep of a row
/// whose process died, which arrives here as a row that is already saved.
///
/// Answers the daily podcast it wrote, if it did, for its caller to have said
/// aloud: see [`render_podcast`].
pub(super) async fn resume(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    routine: &Routine,
    mut run: RoutineRun,
    prompt: String,
    mode: Mode,
) -> Option<Rendering> {
    let (drafting, read_only) = match &mode {
        Mode::Routine => (None, false),
        Mode::Dream(drafting) => (Some(drafting.clone()), false),
        Mode::Brief(_) => (None, true),
    };
    // A dream's writes are proposals and a brief writes nothing, so only a
    // routine's own run changes mail.
    let changes_mail = matches!(mode, Mode::Routine);
    // Claimed for as long as this call is on the stack, so the sweep above can
    // tell a run this process is carrying out from one a dead process left.
    let _claim = service.claim_run(run.id.to_string());
    run.begin();
    save_run(vault, &run).await;
    // The credential check is first and is a *skip*, not a failure: an
    // assistant that is switched off has not failed at anything, and the
    // reason is the useful part. Read as `core::Result<Result<_, String>>`
    // rather than converted through `?` -- the message a person sees is
    // `jatayu_core::Error`'s own text, and running this through
    // `CommandError` first would prefix it with a code nobody asked to read.
    //
    // Checked on the model the routine runs on, so one set to the small
    // model when there is none says so here rather than failing at the model.
    let tier = routine.model.unwrap_or(jatayu_core::llm::ModelTier::Medium);
    let unusable = blocking({
        let vault = vault.clone();
        move || Ok(vault.agent_credentials(tier).map(|_| ()).map_err(|e| e.to_string()))
    })
    .await;
    if let Some(reason) = unusable.unwrap_or_else(|e| Err(e.to_string())).err() {
        run.outcome = Outcome::Skipped;
        run.reason = reason;
        run.finished_at = Some(service.now());
        run.seen = true;
        save_run(vault, &run).await;
        if let Some(slot) = run.slot {
            stamp_async(vault, routine, slot).await;
        }
        service.events().changed(run_change(run.id));
        return None;
    }

    // The transcript. Named after the routine so the rail's thread list reads,
    // and carrying the run so `chats_only` keeps it out of that list.
    let title =
        if is_daytime_run(routine, &run) { run.routine_name.clone() } else { routine.name.clone() };
    let conversation = Conversation::for_run(run.id, title);
    let saved_conversation = blocking({
        let vault = vault.clone();
        let conversation = conversation.clone();
        move || Ok(vault.save_conversation(&conversation)?)
    })
    .await;
    if saved_conversation.is_ok() {
        run.conversation_id = Some(conversation.id);
        save_run(vault, &run).await;
    }

    // Who it can ask, and where its result goes -- only for a person's own
    // routine: a dream's work is proposals, decided in the app.
    let desk = if drafting.is_none() { desk_for(service, routine) } else { None };
    let clock = Arc::new(WaitClock::default());
    let reach = reach_for(service, vault, routine, run.conversation_id, desk, &clock).await;

    tracing::info!(routine = %routine.name, "running a routine");
    // What the tray says while this is going on. Cleared below whatever
    // happens, including a timeout.
    service.set_running_routine(Some(routine.name.clone()));
    let turn = Turn {
        caller_withheld: Vec::new(),
        spoken_confidence: None,
        service: service.clone(),
        vault: vault.clone(),
        pending: service.pending(),
        conversation: conversation.id,
        prompt,
        pictures: Vec::new(),
        files: Vec::new(),
        on_screen: None,
        page: None,
        // Nothing is listening: there is no window on the other end of a
        // scheduled run. The events are dropped rather than buffered, and what
        // is kept is the transcript in the vault.
        channel: Arc::new(|_: AgentEvent| {}),
        unattended: Some(run.id),
        drafting,
        spoken: false,
        voice_approves: false,
        woken: false,
        reach,
        job: None,
        follow_up: None,
        about_job: None,
        // How far, and on which model: the routine's own say, where it has
        // one, and the assistant's otherwise.
        max_steps: routine.max_steps,
        tier: Some(tier),
        read_only,
        effort: routine.effort,
    };

    let mut wrote = Vec::new();
    // What a brief said of what was learned, to take effect once it is kept.
    let mut tellings = Vec::new();
    match run_within_budget(crate::agent::run_turn_routed(turn), &clock).await {
        Some(Ok(turned)) => {
            run.steps = turned.steps;
            wrote = turned.wrote;
            match mode {
                // Taken apart and kept before anything is delivered, so the
                // phone and the email get the written brief without its
                // section marks, and a call gets the spoken one.
                Mode::Brief(digest) => {
                    let settings = blocking({
                        let vault = vault.clone();
                        move || Ok(vault.agent_settings().unwrap_or_default())
                    });
                    let settings = settings.await.unwrap_or_default();
                    let (manner, hour24) = (&settings.instructions, settings.hour24 == Some(true));
                    let (extra, now) = (&routine.instructions, service.now());
                    match crate::brief::keep(*digest, &turned.text, extra, manner, hour24, now) {
                        Some(mut brief) => {
                            tellings = crate::learning::tell::into_brief(vault, &mut brief).await;
                            run.finish(Outcome::Done, brief.markdown());
                            run.brief = Some(Box::new(brief));
                        }
                        None => run.fail("it finished without writing the brief"),
                    }
                }
                _ => {
                    run.finish(Outcome::Done, turned.text);
                    // Nothing to look at, so nothing to count on the app bar:
                    // the run stays in the log with its one line.
                    if jatayu_core::routine::is_nothing_to_report(&run.summary) {
                        run.seen = true;
                    }
                }
            }
        }
        Some(Err(e)) => {
            match quota_pause(&e) {
                // A month's share of the server's models used up mid-run is
                // a wait, not a failure: skipped, so it starts no failure
                // streak and tells nobody, and its slot is stamped below so
                // the next one is tried when it comes round.
                Some(reason) => {
                    run.reason = reason;
                    run.finish(Outcome::Skipped, String::new());
                    run.seen = true;
                }
                None => run.fail(e.to_string()),
            }
        }
        None => run.fail(format!(
            "it was still going after {} minutes and was stopped",
            RUN_TIMEOUT.as_secs() / 60
        )),
    }

    service.routine_finished_running(&routine.name);
    if changes_mail && let Some(conversation) = run.conversation_id {
        let listed = blocking({
            let vault = vault.clone();
            move || Ok(mail_changes(&vault.messages(conversation)?))
        })
        .await
        .unwrap_or_default();
        list_mail_changes(&mut run, &listed);
    }
    // News or not -- the first failure of a streak is, the rest are not --
    // decided once, for the notification and the deliveries alike.
    let news = is_news(service, routine, &run);
    // A daytime run's account is the app's own record, in its log: not news
    // for the person, who hears from the assistant by what it chooses to
    // send. One that failed is news, once.
    let daytime = is_daytime_run(routine, &run);
    let news = news && !(daytime && run.outcome == Outcome::Done);
    if daytime && run.outcome == Outcome::Done {
        run.seen = true;
    }
    if news {
        run.delivered = crate::delivery::deliver(service, vault, routine, &run).await;
    }
    if save_run(vault, &run).await && run.outcome == Outcome::Done {
        crate::learning::tell::told(service, vault, &tellings).await;
    }
    if let Some(slot) = run.slot {
        stamp_async(vault, routine, slot).await;
    }
    // A podcast is ready when it can be played, not when it is written: its
    // announcement waits for its audio, below.
    let rendering = has_script_to_say(&run);
    if news && !rendering {
        announce(service, routine, &run);
    }
    // What the run *wrote*, and then the run itself. Only the second of these
    // used to be raised, so a window with the Notes app open went on showing
    // yesterday's list after the morning brief had written into it: the run
    // appeared in the Assistant app and the note it made appeared nowhere
    // until somebody switched apps.
    for (kind, ids) in wrote {
        service.events().changed(change_for(kind, ids, Some("assistant".to_string())));
    }
    service.events().changed(run_change(run.id));

    // Said aloud next, by whoever called this: a quarter of an hour of speech
    // takes the voice minutes, and where it is done matters to what else the
    // scheduler can do meanwhile -- see `carry_out`.
    rendering.then_some(Rendering { run, news })
}

/// The mail a run took out of sight or sent somewhere else, a line for each
/// kind, counted from its transcript: "Moved 3 conversations to Trash". A call
/// that failed or was not allowed changed nothing.
fn mail_changes(messages: &[Message]) -> Vec<String> {
    let mut calls = HashMap::new();
    let mut done: [HashSet<String>; 5] = Default::default();
    for message in messages {
        for call in &message.tool_calls {
            calls.insert(call.id.as_str(), call);
        }
        if message.role != Role::Tool || message.failed {
            continue;
        }
        let Some(call) = message.tool_call_id.as_deref().and_then(|id| calls.remove(id)) else {
            continue;
        };
        let (at, key) = match mail_change(&call.name, &call.arguments) {
            Some(MailChange::Trashed) => (0, "thread_id"),
            Some(MailChange::Spammed) => (1, "thread_id"),
            Some(MailChange::Snoozed) => (2, "thread_id"),
            Some(MailChange::Filed) => (3, "sender"),
            Some(MailChange::Blocked) => (4, "email"),
            Some(MailChange::LetThrough) | None => continue,
        };
        // `screen_sender` names the sender `email`, `file_mail_from` `sender`.
        let what = call.arguments.get(key).or_else(|| call.arguments.get("email"));
        let what = what.and_then(|v| v.as_str()).unwrap_or_default();
        done[at].insert(what.trim().to_lowercase());
    }
    let words = [
        ("Moved", "conversation", " to Trash"),
        ("Moved", "conversation", " to Spam"),
        ("Snoozed", "conversation", ""),
        ("Filed mail from", "sender", ""),
        ("Blocked", "sender", " and moved their mail to Trash"),
    ];
    done.iter()
        .zip(words)
        .filter(|(set, _)| !set.is_empty())
        .map(|(set, (did, noun, after))| {
            let s = if set.len() == 1 { "" } else { "s" };
            format!("{did} {} {noun}{s}{after}", set.len())
        })
        .collect()
}

/// End `run`'s summary with what it did to mail, and leave it unread: mail
/// that was hidden is something to look at, whatever the run itself said.
fn list_mail_changes(run: &mut RoutineRun, listed: &[String]) {
    if listed.is_empty() {
        return;
    }
    if jatayu_core::routine::is_nothing_to_report(&run.summary) {
        run.summary.clear();
    }
    if !run.summary.trim().is_empty() {
        run.summary.push_str("\n\n");
    }
    run.summary.push_str(&listed.join("\n\n"));
    run.seen = false;
}

/// Answers the skipped run's id, for the change that says so.
pub(super) fn skip(
    vault: &Arc<Vault>,
    routine: &Routine,
    slot: Option<jiff::Timestamp>,
    reason: String,
) -> RoutineRunId {
    tracing::info!(routine = %routine.name, %reason, "skipping a routine");
    let run = RoutineRun::skipped(routine, slot, reason);
    let _ = vault.save_run(&run);
    run.id
}

/// Record that this routine has now dealt with `slot`.
///
/// Stamped for a skip as well as a run, or the same missed moment is reported
/// again on every tick for the rest of the day.
///
/// Re-read rather than written back from the copy the run started with. A run
/// may take a quarter of an hour, and in that time somebody can switch the
/// routine off, rewrite its instructions or delete it -- and `put_routine` is
/// an upsert, so writing back the old copy would undo the edit or resurrect
/// the routine with an empty log. What this is allowed to change is one field.
pub(super) fn stamp(vault: &Arc<Vault>, routine: &Routine, slot: jiff::Timestamp) {
    // Gone while it ran. Nothing to stamp, and nothing to bring back.
    let Ok(mut current) = vault.routine(routine.id) else { return };
    current.last_run_at = Some(slot);
    let _ = vault.save_routine(&current);
}

/// Run [`stamp`] off the async runtime.
///
/// The Missed arm and the abandoned-run sweep call `stamp` directly, because
/// each is already inside a `blocking` closure doing everything it needs in
/// one trip; `resume` is not -- it calls this between two `.await`s of its
/// own -- so it gets a version that takes the hop itself.
async fn stamp_async(vault: &Arc<Vault>, routine: &Routine, slot: jiff::Timestamp) {
    let vault = vault.clone();
    let routine = routine.clone();
    let _ = blocking(move || {
        stamp(&vault, &routine, slot);
        Ok(())
    })
    .await;
}

/// Save a run's row off the async runtime.
///
/// `resume` saves the row at every one of its transitions -- begun, skipped,
/// connected to its transcript, finished -- and every one of those points is
/// separated from the next by something that awaits, most of all the model
/// turn itself, so the four saves cannot be grouped into one trip to the
/// blocking pool the way the sweeps above group theirs. Answers whether it
/// was saved.
async fn save_run(vault: &Arc<Vault>, run: &RoutineRun) -> bool {
    let vault = vault.clone();
    let run = run.clone();
    blocking(move || Ok(vault.save_run(&run)?)).await.is_ok()
}

/// The change every run's write raises, naming the run, so a window can
/// read that one rather than the whole log.
pub(super) fn run_change(id: RoutineRunId) -> Change {
    Change {
        kind: Kind::RoutineRun,
        op: Op::Updated,
        id: Some(id.to_string()),
        ids: Vec::new(),
        origin: Some("assistant".to_string()),
    }
}

/// "07:00", in the person's own zone.
pub(super) fn clock_of(slot: jiff::Timestamp, now: &jiff::Zoned) -> String {
    let local = slot.to_zoned(now.time_zone().clone());
    format!("{:02}:{:02}", local.hour(), local.minute())
}

/// "40 minutes", "3 hours". Rounded, because this goes in a sentence.
pub(super) fn pretty_minutes(seconds: i64) -> String {
    let minutes = (seconds / 60).max(0);
    if minutes < 90 {
        return format!("{minutes} minutes");
    }
    let hours = (minutes + 30) / 60;
    if hours < 36 {
        return format!("{hours} hours");
    }
    format!("{} days", (hours + 12) / 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_used_up_share_pauses_a_run_and_anything_else_fails_it() {
        // As the turn leaves it: the code, and the sentence alone.
        let by_code = crate::error::CommandError::new(
            crate::error::codes::QUOTA_REACHED,
            "Your share is used up.",
        );
        assert_eq!(quota_pause(&by_code).as_deref(), Some("Your share is used up."));
        // As rig left it, before anything has read it.
        let text = format!(
            "Completion error: Http client error: {} Your share is used up.",
            jatayu_core::usage::QUOTA_MARK
        );
        let by_mark = crate::error::CommandError::new(crate::error::codes::AGENT, text);
        let reason = quota_pause(&by_mark).expect("the marker is recognised");
        assert!(reason.contains("Your share is used up."), "{reason}");
        assert!(!reason.contains("Completion error"), "{reason}");
        let other = crate::error::CommandError::new(
            crate::error::codes::AGENT,
            "Http client error: connection refused",
        );
        assert_eq!(quota_pause(&other), None);
    }

    #[test]
    fn a_run_that_hid_mail_says_so_and_stays_unread() {
        use jatayu_core::agent::ToolCall;
        use serde_json::json;
        let conversation = jatayu_core::ConversationId::new();
        let mut messages = Vec::new();
        let mut call = |id: &str, name: &str, arguments, failed: bool| {
            let call = ToolCall { id: id.into(), name: name.into(), arguments };
            let mut asked = Message::assistant(conversation, "");
            asked.tool_calls.push(call.clone());
            messages.push(asked);
            let outcome = if failed { Err("no".into()) } else { Ok("done".into()) };
            messages.push(Message::tool_result(conversation, &call, outcome, None));
        };
        call("1", "trash_thread", json!({ "thread_id": "a" }), false);
        call("2", "move_thread", json!({ "thread_id": "b", "to": "trash" }), false);
        call("3", "trash_thread", json!({ "thread_id": "c" }), true);
        call("4", "file_mail_from", json!({ "sender": "Dana@example.com" }), false);
        call("5", "archive_thread", json!({ "thread_id": "d" }), false);
        let listed = mail_changes(&messages);
        assert_eq!(listed, ["Moved 2 conversations to Trash", "Filed mail from 1 sender"]);

        let trigger = jatayu_core::routine::Trigger::Manual;
        let routine = Routine::new("Tidy", "tidy my inbox", trigger);
        let mut run = RoutineRun::new(&routine, None);
        run.finish(Outcome::Done, jatayu_core::routine::NOTHING_TO_REPORT);
        run.seen = true;
        list_mail_changes(&mut run, &listed);
        assert!(!run.seen);
        assert_eq!(run.summary, "Moved 2 conversations to Trash\n\nFiled mail from 1 sender");
    }

    #[test]
    fn a_lateness_reads_as_a_person_would_say_it() {
        assert_eq!(pretty_minutes(0), "0 minutes");
        assert_eq!(pretty_minutes(40 * 60), "40 minutes");
        assert_eq!(pretty_minutes(3 * 3600), "3 hours");
        assert_eq!(pretty_minutes(3 * 86_400), "3 days");
        assert_eq!(pretty_minutes(-5), "0 minutes", "a clock that went backwards");
    }
}
