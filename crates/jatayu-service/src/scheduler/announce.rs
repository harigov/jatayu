//! Saying that a run finished: whether it is news, the notification, the
//! notice kept, and a podcast's sound.

use super::dream::is_daytime_run;
use super::run::run_change;
use crate::ctx::Scope;
use crate::events::{Change, Kind, Notification, Op};
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::brief::BriefKind;
use jatayu_core::routine::{Outcome, Routine, RoutineRun};
use std::sync::Arc;

/// A daily podcast that was written, kept and delivered, and is waiting to be
/// said aloud.
pub(super) struct Rendering {
    pub(super) run: RoutineRun,
    /// Whether its run is news, and so announced when its audio is ready.
    pub(super) news: bool,
}

/// Whether `run` is a daily podcast that was written and has a script to say.
pub(super) fn has_script_to_say(run: &RoutineRun) -> bool {
    run.outcome == Outcome::Done
        && run.brief.as_deref().is_some_and(|b| b.kind == BriefKind::Podcast && b.script.is_some())
}

/// Say a podcast's script into audio, keep the audio on the brief, and put it
/// first in Up Next -- the last steps of a daily podcast, after it was written,
/// kept and delivered.
///
/// A failure at any of them leaves the written podcast as it is and says why
/// on the run, where the log shows it: a voice that is not set up, a disk that
/// is full. The audio is only ever missing, never the brief. A brief with no
/// audio has not told anybody anything, so the next podcast covers its
/// stories again (`jatayu_assistant::brief::podcast_digest`).
pub(super) async fn render_podcast(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    routine: &Routine,
    rendering: Rendering,
) {
    use jatayu_core::news::{AddedBy, ContentRef};
    let Rendering { run, news } = rendering;
    let Some(brief) = run.brief.as_deref() else { return };
    let Some(script) = brief.script.clone() else { return };
    let name = jatayu_assistant::brief::podcast_title(brief.day);
    // Left off when the scheduler is told to stop, as a run waiting on an
    // answer is: a quarter of an hour of speech takes minutes, and quitting
    // should not wait for them. Dropped, the render writes nothing.
    let mut stopping = service.runs_withdrawn();
    let stopped = async move {
        loop {
            if *stopping.borrow_and_update() {
                return;
            }
            if stopping.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    };
    let rendered = tokio::select! {
        rendered = crate::speech::render::render_script(
            service,
            &script,
            jatayu_core::news::podcast::DAILY_DIR,
            &name,
            &|_| {},
        ) => rendered,
        () = stopped => Err(crate::error::CommandError::new(
            crate::error::codes::CANCELLED,
            "the application was closing",
        )),
    };

    let mut reason = String::new();
    let mut audio = None;
    match rendered {
        Ok(file) => {
            audio = Some(file.id);
            // The file is the render's to leave and the caller's to announce:
            // the Files app and the player learn of it here, before Up Next
            // names it.
            service.events().changed(Change {
                kind: Kind::File,
                op: Op::Created,
                id: Some(file.id.to_string()),
                ids: Vec::new(),
                origin: None,
            });
            // Put first, so that playing Up Next plays it.
            if let Err(e) = crate::news::queue::add(
                service,
                ContentRef::File(file.id),
                jatayu_core::QueuePlace::Next,
                AddedBy::Daily,
            )
            .await
            {
                reason = format!(
                    "the audio is in Files, but could not be put in Up Next: {}",
                    e.message
                );
            }
        }
        Err(e) => reason = format!("the audio could not be made: {}", e.message),
    }
    if !reason.is_empty() {
        tracing::warn!(routine = %routine.name, %reason, "a daily podcast has no audio");
    }

    // The run as it is now -- somebody may have looked at it, or the
    // deliveries may have been recorded since -- not the copy this started with.
    let id = run.id;
    let kept = blocking({
        let vault = vault.clone();
        move || {
            let mut run = vault.run(id)?;
            if let Some(brief) = run.brief.as_deref_mut() {
                brief.audio = audio;
            }
            run.reason = reason;
            vault.save_run(&run)?;
            Ok(run)
        }
    })
    .await;
    if let Ok(run) = &kept
        && news
    {
        announce(service, routine, run);
    }
    service.events().changed(run_change(id));
}

/// Whether a finished run is news, keeping the failure streak's books as it
/// decides.
///
/// A run that worked is news unless it did and said nothing at all, and it
/// ends any streak of failures. A failure is news the first time in a streak
/// only: a routine whose endpoint has been unreachable every morning for a
/// week says so once rather than seven times -- the same courtesy
/// `feed_failed` extends to a calendar that has stopped answering. A skip is
/// never news: it is a row somebody will see when they look.
pub(super) fn is_news(service: &Arc<Service>, routine: &Routine, run: &RoutineRun) -> bool {
    match run.outcome {
        Outcome::Done => {
            service.routine_recovered(routine.id.to_string());
            // A run that looked and found nothing worth their attention says so
            // in so many words (`NOTHING_TO_REPORT`) and goes unannounced: a
            // sweep that runs twice a day would otherwise be two messages a
            // day saying there is nothing to say.
            !(run.summary.trim().is_empty() && run.steps == 0)
                && !jatayu_core::routine::is_nothing_to_report(&run.summary)
        }
        Outcome::Failed => service.routine_failed(routine.id.to_string()),
        Outcome::Skipped | Outcome::Queued | Outcome::Running => false,
    }
}

/// Say something about a run [`is_news`] said was news.
///
/// Keyed so that a repetition replaces its predecessor rather than stacking.
/// The title names the routine and never carries what it found: this is the
/// one notification in the application that will routinely be drawn over a
/// lock screen.
///
/// The *subject* is part of the key on the way out, and is not on the way in.
/// A query trigger produces one run, and one notification, per thing it
/// matched -- two meetings in the next hour are two briefs -- and keyed on the
/// routine alone the second silently replaced the first, so one of the two
/// pieces of work was never seen. A failure is still keyed on the routine
/// alone, because a routine that cannot reach its model fails once per subject
/// for the same single reason, and saying so ten times is the noise the key
/// exists to prevent.
///
/// Then the result is recorded with the notices router ([`record_result`]),
/// after the notification so that the record replaces the one the router's
/// sink made of it.
pub(super) fn announce(service: &Arc<Service>, routine: &Routine, run: &RoutineRun) {
    // A daytime run of the nightly dream goes by its own name.
    let name = if is_daytime_run(routine, run) { &run.routine_name } else { &routine.name };
    let key = announce_key(routine, run);
    let mut notification = match run.outcome {
        Outcome::Done => Notification::new(crate::events::Level::Info, format!("{name} is ready")),
        Outcome::Failed => {
            Notification::warning(format!("{name} could not run")).body(run.reason.clone())
        }
        Outcome::Skipped | Outcome::Queued | Outcome::Running => return,
    }
    .domain(Scope::Agent)
    .for_user()
    .key(key.clone())
    .run(run.id);
    // What it found is in its chat, which is where its record opens too.
    if let Some(conversation) = run.conversation_id {
        notification = notification.opens(jatayu_core::notice::chat_address(conversation));
    }
    service.events().notify(notification);
    record_result(service, run, name, key);
}

/// The key [`announce`]'s notification goes by: the routine, and for a run
/// that worked its subject as well -- see [`announce`] for why a failure
/// leaves the subject out.
fn announce_key(routine: &Routine, run: &RoutineRun) -> String {
    let routine_key = format!("routine:{}", routine.id);
    match (run.outcome, &run.subject) {
        (Outcome::Done, Some(subject)) => format!("{routine_key}:{subject}"),
        _ => routine_key,
    }
}

/// Record a result [`announce`] has just told of with the notices router:
/// source `routines`, about the routine, under the notification's own key,
/// with every place it went -- the phone, a call or the email as
/// [`crate::delivery::deliver`] wrote them down, and the desktop for the
/// notification. Only a record: each of those has already happened, exactly
/// as before notices existed. A place it did not get to is written down
/// with why, as the run's log has it.
fn record_result(service: &Arc<Service>, run: &RoutineRun, name: &str, key: String) {
    use jatayu_core::notice::{Channel, Notice, Urgency, plain};
    let now = service.now();
    let (text, detail) = match run.outcome {
        Outcome::Failed => {
            let why = plain(&run.reason);
            let text = if why.is_empty() {
                format!("{name} could not run.")
            } else {
                format!("{name} could not run: {why}")
            };
            (text, run.reason.clone())
        }
        // The first thing it said; a brief's is its headline.
        _ => {
            let first = run.summary.lines().map(plain).find(|line| !line.is_empty());
            // The list of notices is read by the assistant as well, so what a brief says
            // from Money and Health stays in the brief.
            let detail = match &run.brief {
                Some(brief) => (**brief).clone().for_a_model().markdown(),
                None => run.summary.clone(),
            };
            (first.unwrap_or_else(|| format!("{name} is ready.")), detail)
        }
    };
    let mut notice = Notice::new("routines", name, text, Urgency::Normal, now)
        .with_about(name)
        .with_key(key)
        .with_detail(detail)
        .with_conversation(run.conversation_id)
        .with_domain(Some(Scope::Agent.as_str()));
    notice.run = Some(run.id);
    let mut channels = Vec::new();
    for delivered in &run.delivered {
        let channel = crate::delivery::channel_of(delivered);
        if delivered.ok {
            channels.push(channel);
        } else {
            notice.delivered(channel, false, delivered.detail.clone(), now);
        }
    }
    channels.push(Channel::Desktop);
    service.notice_delivered(notice, &channels);
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::routine::Trigger;

    // ---- a run with nothing to report -------------------------------------

    fn done(summary: &str, steps: u32) -> RoutineRun {
        let routine = Routine::new(
            "Sweep",
            "Look over what is waiting.",
            jatayu_core::routine::Trigger::Manual,
        );
        let mut run = RoutineRun::new(&routine, None);
        run.steps = steps;
        run.finish(Outcome::Done, summary);
        run
    }

    #[test]
    fn a_run_that_found_nothing_to_report_is_not_news_and_a_run_that_did_is() {
        let service = Arc::new(Service::new());
        let routine = Routine::new("Sweep", "Look.", jatayu_core::routine::Trigger::Manual);
        assert!(is_news(&service, &routine, &done("The 3 pm needs the deck.", 4)));
        assert!(!is_news(&service, &routine, &done("Nothing to report.", 4)), "said so, so quiet");
        assert!(!is_news(&service, &routine, &done("  nothing to report  ", 4)));
        assert!(!is_news(&service, &routine, &done("", 0)), "no words, no steps: as before");
        assert!(is_news(&service, &routine, &done("", 3)), "steps but no words: still news");
        assert!(
            is_news(&service, &routine, &done("Nothing to report, except the dentist.", 4)),
            "only the whole of the message is the signal"
        );
    }

    // ---- a result recorded as a notice -------------------------------------

    /// The notifications the service raised, as a window would get them.
    #[derive(Default)]
    struct Banners(std::sync::Mutex<Vec<Notification>>);

    impl crate::events::EventSink for Banners {
        fn notify(&self, notification: Notification) {
            self.0.lock().unwrap().push(notification);
        }
    }

    #[test]
    fn an_announced_result_is_recorded_as_a_routines_notice_with_where_it_went() {
        use jatayu_core::notice::Channel;
        use jatayu_core::routine::{Delivered, DeliveredTo};
        let banners = Arc::new(Banners::default());
        let service = Arc::new(Service::new());
        service.set_events(banners.clone());
        let routine = Routine::new("Morning brief", "Say what is due.", Trigger::Manual);
        let mut run = RoutineRun::new(&routine, None);
        run.steps = 3;
        run.finish(Outcome::Done, "# A light day\n\nTwo meetings, both after lunch.");
        run.delivered = vec![
            Delivered { to: DeliveredTo::Phone, ok: true, detail: "your phone".into() },
            Delivered { to: DeliveredTo::Email, ok: false, detail: "mail is switched off".into() },
        ];
        announce(&service, &routine, &run);

        let key = format!("routine:{}", routine.id);
        {
            let banners = banners.0.lock().unwrap();
            assert_eq!(banners.len(), 1, "one notification, as before");
            assert_eq!(banners[0].title, "Morning brief is ready");
            assert_eq!(banners[0].key.as_deref(), Some(key.as_str()));
        }
        let open: Vec<_> = service.notices_now().into_iter().filter(|n| n.is_open()).collect();
        assert_eq!(open.len(), 1, "the record replaced the notification's own: {open:?}");
        let notice = &open[0];
        assert_eq!(notice.source, "routines");
        assert_eq!(notice.title, "Morning brief");
        assert_eq!(notice.about, "Morning brief");
        assert_eq!(notice.run, Some(run.id));
        assert_eq!(notice.text, "A light day", "the first thing it said");
        assert_eq!(notice.key.as_deref(), Some(key.as_str()));
        assert_eq!(notice.domain.as_deref(), Some("agent"));
        assert!(notice.legacy);
        let went: Vec<_> = notice.deliveries.iter().map(|d| (d.channel, d.ok)).collect();
        assert_eq!(
            went,
            [(Channel::Email, false), (Channel::Push, true), (Channel::Desktop, true)]
        );
        assert_eq!(notice.deliveries[0].detail, "mail is switched off");

        // A failure says so, under the routine's key alone.
        let mut failed = RoutineRun::new(&routine, None);
        failed.subject = Some("standup".into());
        failed.fail("the model could not be reached");
        announce(&service, &routine, &failed);
        let open: Vec<_> = service.notices_now().into_iter().filter(|n| n.is_open()).collect();
        assert_eq!(open.len(), 1, "a newer word on the routine replaces the older");
        assert_eq!(open[0].text, "Morning brief could not run: the model could not be reached");
        assert_eq!(open[0].key.as_deref(), Some(key.as_str()));
    }
}
