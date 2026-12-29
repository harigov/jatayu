//! Reaching the person with something a background job has to say.
//!
//! A watch that sees CI finish, a project that reaches a milestone, a watch
//! that runs out of time: each makes an [`Update`] and hands it to
//! [`Service::deliver_update`], which decides where it goes. Nothing that
//! makes an update knows about calls or voice sessions, so a new kind of job
//! -- or anything else with news -- only has to make one.
//!
//! # Where an update goes
//!
//! All of these that apply, at once:
//!
//! 1. **The thread.** A system line in the conversation the job was started
//!    in, so the model reads it there next turn and the person sees it in the
//!    rail. Also in the conversation of any open voice session, when that is
//!    another one, so "stop that one" said aloud has it in front of the model
//!    -- but never in a pinned chat the job was not started in.
//! 2. **A voice session.** Every open one -- at this computer or on a call --
//!    is handed the update to say ([`VoiceInput::Update`]). The session says it
//!    at its next chance: never over the person, never over its own reply.
//!    In quiet hours ([`jatayu_core::QuietHours`]) it is held instead, and
//!    handed over once they end if the session is still open.
//! 3. **A call.** When the job asked for one ([`Update::call_me`]), no voice
//!    session is open and it is not quiet hours, the owner is rung through
//!    [`Service::call_owner`]. When no phone could ring, or the call was
//!    declined, it falls through to the notification.
//! 4. **A notification.** On this computer, when neither a voice session nor
//!    a call took it. Its body says where the news is from, in our words and
//!    none of its own: it may be drawn over a lock screen, the rule
//!    `scheduler::announce` keeps. The notices router may carry it on to the
//!    phone app or by email.
//!
//! # Things decided here
//!
//! - **Quiet hours** are read from the settings when an update is delivered,
//!   and only when a voice session or a call could be affected. No vault, or
//!   settings that cannot be read, is not quiet. What a quiet hour holds is
//!   what would have been *said*; the thread and the notification are never
//!   held.
//! - **A held update is not "voice".** Nothing has been said, so the
//!   notification is raised: silent, and without the news in it. So
//!   [`Delivered::sent_to`] is never empty -- whatever else, something is
//!   always in it, which is what the jobs' worker needs to mark an update
//!   delivered rather than send it again.
//! - **A held update is for the sessions that were open when it was held**,
//!   not for one opened later: it is released only to those, and only if they
//!   are still open.
//! - **Voice sessions are held weakly.** The registry must not be the thing
//!   that keeps a session's input open: a transport that drops its input
//!   without a stop is how a session ends (`session`'s rule 9).
//! - **What is said leads with who it is from**, so "It failed." is not left
//!   to say which watch, unless the words already begin with it.
//! - **A call carries on in the job's conversation**, so the follow-up
//!   questions the person asks on it are about what they were just told.
//! - **Every update is recorded as a notice** once it has gone, with where it
//!   went ([`Service::notice_delivered`]). The record changes nothing above:
//!   the router adds a channel only when the person asked for one.
//!
//! See `docs/plans/watches.md`, "Reaching you", and `docs/plans/notices.md`.
//!
//! [`VoiceInput::Update`]: crate::voice::VoiceInput::Update

use crate::agent::Asker;
use crate::asking_phone::PhoneAsker;
use crate::ctx::Scope;
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::push::CallDelivered;
use crate::service::{Service, blocking};
use crate::voice::VoiceInput;
use jatayu_core::notice::{Channel, MAX_TEXT_CHARS, Notice, Urgency, chat_address, plain};
use jatayu_core::{AgentSettings, ConversationId, Error, JobId, Message};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{UnboundedSender, WeakUnboundedSender};

/// What a routine or job's question or result is about: its name, the
/// conversation it carries on in, and the background job it is from, when it
/// is one's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromRun {
    pub routine: String,
    /// The run's transcript. `None` only for a run whose transcript could
    /// not be saved, and for a background job's update, which carries on
    /// nowhere: a reply to it is routed by [`FromRun::job`] instead.
    pub conversation: Option<ConversationId>,
    /// The background job the message is from, if it is one's: a reply to
    /// it is then a turn about that job.
    pub job: Option<JobId>,
}

/// Something to tell the person.
#[derive(Debug, Clone)]
pub struct Update {
    /// The job it is from, when it is from one.
    pub job: Option<JobId>,
    /// Who it is from, for the notification's title: "Watch: CI on pull
    /// request 412".
    pub from: String,
    /// What to tell them, in Markdown, short enough for a phone. Said aloud as
    /// it is written, so a sentence or three.
    pub text: String,
    /// The conversation it belongs to -- where the job was started -- which
    /// gets it as a system line. `None` for a job started from the Assistant
    /// app or the CLI.
    pub conversation: Option<ConversationId>,
    /// Ring the owner with it rather than writing, when nobody is talking to
    /// the assistant already. See [`jatayu_core::JobRules::call_me`].
    pub call_me: bool,
}

/// Where an update went: `"thread"`, `"voice"`, `"held"` (for a voice
/// session, until quiet hours end), `"call"`, `"phone"` (rung on the app on
/// their phone, where the missed call is), `"notification"`. Kept on the
/// job's [`jatayu_core::JobUpdate::sent_to`] for its card. Never empty when
/// it comes from [`Service::deliver_update`]: an update neither a call nor a
/// voice session took is a notification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delivered {
    pub sent_to: Vec<String>,
}

impl Delivered {
    /// Whether anything at all took it.
    pub fn reached(&self) -> bool {
        !self.sent_to.is_empty()
    }
}

/// One open voice session, as the router knows it.
#[derive(Clone)]
pub(crate) struct OpenVoice {
    /// The session's own id in this registry.
    pub id: u64,
    /// The conversation being talked.
    pub conversation: ConversationId,
    /// Where to hand it something to say, held weakly: it must not be the
    /// registry that keeps the session's input open. Gone once the transport
    /// has dropped every strong sender, and closed once the session ends --
    /// either is how a dead one is noticed and dropped.
    pub input: WeakUnboundedSender<VoiceInput>,
}

impl OpenVoice {
    /// A way to send to the session, if it is still there.
    pub(crate) fn sender(&self) -> Option<UnboundedSender<VoiceInput>> {
        self.input.upgrade().filter(|input| !input.is_closed())
    }
}

/// An update held for voice sessions until quiet hours end.
pub(crate) struct Held {
    /// The words to say.
    pub spoken: String,
    /// The sessions that were open when it was held ([`OpenVoice::id`]): it is
    /// for them, and not for one opened since.
    pub sessions: Vec<u64>,
}

/// The router's session state, held by [`Service`]: the voice sessions open
/// now, and the updates held for them until quiet hours end.
#[derive(Default)]
pub struct ReachState {
    pub(crate) voices: Mutex<Vec<OpenVoice>>,
    pub(crate) next_voice: Mutex<u64>,
    /// Updates held for voice sessions during quiet hours, oldest first.
    /// Not capped: each is a few sentences, and the session that hears them
    /// says how many there are rather than reading out a long night.
    pub(crate) held: Mutex<Vec<Held>>,
}

impl Service {
    /// Send `update` wherever it should go -- see the module docs -- and say
    /// where it went. Never fails: a way that is down is skipped and logged.
    /// An update that neither a call nor a voice session took is a
    /// notification on this computer.
    pub async fn deliver_update(self: &Arc<Self>, update: Update) -> Delivered {
        let spoken = spoken_text(&update.from, &update.text);
        let voices = self.open_voices();
        // Quiet hours are about speaking: what a voice session would say, and
        // a call. Nothing else is looked up for them.
        let quiet = (!voices.is_empty() || update.call_me) && self.quiet_now().await;

        // 1. The thread.
        let thread = self.write_thread(&update, &voices).await;
        // 2. Voice. A session is told at once.
        let (voice, held) = self.hand_to_voices(&voices, &spoken, quiet);
        // 3. A call when the job asked for one, nobody is talking and it is
        // not quiet hours. Only a phone app that was actually rung counts:
        // declined or not rung at all falls through to the notification.
        let (call, phone) = if update.call_me && voices.is_empty() && !quiet {
            let from = FromRun {
                routine: update.from.clone(),
                conversation: update.conversation,
                job: update.job,
            };
            match self.call_owner(from, spoken.clone()).await {
                CallDelivered::PickedUp => (true, false),
                CallDelivered::LeftOnPhone { .. } => (false, true),
                CallDelivered::Declined | CallDelivered::NotRung { .. } => (false, false),
            }
        } else {
            (false, false)
        };
        // 4. A notification, when nobody was told in words.
        let notification = !(call || phone || voice);
        let whose = update.job.map_or_else(|| update.from.clone(), |job| job.to_string());
        if notification {
            let mut notification = Notification::new(Level::Info, update_title(&update.from))
                .domain(Scope::Agent)
                .for_user()
                .key(format!("update:{whose}"));
            if let Some(job) = update.job {
                notification = notification.job(job);
            }
            // Its words are in the chat it was asked for in, when they went in.
            let chat = update.conversation.filter(|_| thread);
            notification = notification.body(if chat.is_some() { IN_CHAT } else { IN_WORK });
            if let Some(conversation) = chat {
                notification = notification.opens(chat_address(conversation));
            }
            self.events().notify(notification);
        }

        let mut sent_to = Vec::new();
        for (way, went) in [
            ("thread", thread),
            ("voice", voice),
            ("held", held),
            ("call", call),
            ("phone", phone),
            ("notification", notification),
        ] {
            if went {
                sent_to.push(way.to_string());
            }
        }
        // Only a record, made after everything above has gone and changing
        // none of it: see `crate::notices`.
        self.record_update(&update, &whose, &sent_to);
        Delivered { sent_to }
    }

    /// Record a delivered update with the notices router: source `jobs`,
    /// about the job's title, keyed as its notification is (`update:<job>`)
    /// so the router takes the two for one notice, with where it went.
    ///
    /// What reached the person was decided in [`Service::deliver_update`],
    /// exactly as before notices existed; the router is only told. Asking to
    /// be rung makes it urgent, since that is the job saying it needs them.
    fn record_update(&self, update: &Update, whose: &str, sent_to: &[String]) {
        let now = self.now();
        let urgency = if update.call_me { Urgency::High } else { Urgency::Normal };
        let text = plain(&update.text);
        let clipped = text.chars().count() > MAX_TEXT_CHARS;
        let mut notice = Notice::new("jobs", update_title(&update.from), text, urgency, now)
            .with_key(format!("update:{whose}"))
            .with_job(update.job)
            .with_conversation(update.conversation)
            .with_about(update_about(&update.from))
            .with_domain(Some(Scope::Agent.as_str()));
        if clipped {
            // The line is cut to fit; "tell me more" has the whole of it.
            notice = notice.with_detail(update.text.clone());
        }
        let mut channels = Vec::new();
        for way in sent_to {
            match update_channel(way) {
                // Nothing has been said yet: the sessions hear it when quiet
                // hours end. Written down here, with why, rather than passed
                // on as delivered with nothing to say about it.
                Some(Channel::Brief) => {
                    notice.delivered(Channel::Brief, true, "held for quiet hours", now);
                }
                Some(channel) => channels.push(channel),
                None => {}
            }
        }
        self.notice_delivered(notice, &channels);
    }

    /// Put the update in the thread: a system line in the conversation the job
    /// was started in, and in each open voice session's, when that is another
    /// -- unless that other is pinned: a chat kept for one subject takes only
    /// what was asked for in it, and hears the rest aloud.
    /// Whether any went in. A conversation that is gone, or cannot be written,
    /// is skipped and logged.
    async fn write_thread(&self, update: &Update, voices: &[OpenVoice]) -> bool {
        let Some(vault) = self.get() else { return false };
        let mut conversations: Vec<ConversationId> = Vec::new();
        for id in update.conversation.into_iter().chain(voices.iter().map(|v| v.conversation)) {
            if !conversations.contains(&id) {
                conversations.push(id);
            }
        }
        if conversations.is_empty() {
            return false;
        }
        let line = thread_line(&update.from, &update.text);
        let began_in = update.conversation;
        let written = blocking(move || {
            let mut written = Vec::new();
            for id in conversations {
                let chat = vault.conversation(id);
                if began_in != Some(id) && chat.as_ref().is_ok_and(|c| c.pin.is_some()) {
                    continue;
                }
                let saved =
                    chat.and_then(|_| vault.save_message(&Message::system(id, line.clone())));
                match saved {
                    Ok(()) => written.push(id),
                    // Deleted since: nobody is reading it.
                    Err(Error::NotFound { .. }) => {}
                    Err(e) => {
                        tracing::warn!(
                            conversation = %id, error = %e, "could not put an update in the thread"
                        );
                    }
                }
            }
            Ok(written)
        })
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e.message, "could not put an update in the thread");
            Vec::new()
        });
        for id in &written {
            self.events().changed(Change {
                kind: Kind::Conversation,
                op: Op::Updated,
                id: Some(id.to_string()),
                ids: Vec::new(),
                origin: Some("assistant".to_string()),
            });
        }
        !written.is_empty()
    }

    /// Hand `spoken` to every open voice session, or hold it for them when
    /// it is quiet hours. Answers whether a session was handed it, and whether
    /// it was held.
    fn hand_to_voices(&self, voices: &[OpenVoice], spoken: &str, quiet: bool) -> (bool, bool) {
        if voices.is_empty() {
            return (false, false);
        }
        if quiet {
            let sessions = voices.iter().map(|v| v.id).collect();
            self.reach.held.lock().unwrap().push(Held { spoken: spoken.to_string(), sessions });
            return (false, true);
        }
        let mut handed = false;
        for voice in voices {
            if let Some(input) = voice.sender()
                && input.send(VoiceInput::Update(spoken.to_string())).is_ok()
            {
                handed = true;
                tracing::debug!(session = voice.id, "an update was handed to a voice session");
            }
        }
        (handed, false)
    }

    /// Whether it is quiet hours now. Off, no vault, or settings that cannot
    /// be read: not.
    pub(crate) async fn quiet_now(&self) -> bool {
        let Some(vault) = self.get() else { return false };
        let settings = blocking(move || Ok(vault.agent_settings()?)).await.ok();
        is_quiet(settings.as_ref(), jiff::Timestamp::now())
    }

    /// The voice sessions open now, those that have ended dropped.
    pub(crate) fn open_voices(&self) -> Vec<OpenVoice> {
        let mut voices = self.reach.voices.lock().unwrap();
        voices.retain(|v| v.sender().is_some());
        voices.clone()
    }

    /// Say `spoken` in every voice session open now, at once -- not held for
    /// quiet hours, which the assistant has already weighed. Whether any session
    /// was handed it.
    pub(crate) fn speak_in_open_voices(&self, spoken: &str) -> bool {
        let voices = self.open_voices();
        self.hand_to_voices(&voices, spoken, false).0
    }

    /// Note an open voice session, so updates can be said in it. Called by
    /// [`Service::voice_open`] for every session it starts; `input` is the
    /// session's own sender, and only a weak hold on it is kept, so the entry
    /// is dropped once the transport lets go of it or the session ends.
    /// Returns its id.
    pub(crate) fn register_voice(
        &self,
        conversation: ConversationId,
        input: UnboundedSender<VoiceInput>,
    ) -> u64 {
        let id = {
            let mut next = self.reach.next_voice.lock().unwrap();
            *next += 1;
            *next
        };
        let mut voices = self.reach.voices.lock().unwrap();
        voices.retain(|v| v.sender().is_some());
        voices.push(OpenVoice { id, conversation, input: input.downgrade() });
        id
    }

    /// Whether a chat is in use from anywhere -- a window, a phone, the talk
    /// key: a reply being written in it, or a voice session open in it.
    pub(crate) fn chat_in_use(&self, chat: ConversationId) -> bool {
        self.pending().is_running(chat) || self.open_voices().iter().any(|v| v.conversation == chat)
    }

    /// Whether a voice session is open now, at this computer or on a call.
    pub fn voice_session_open(&self) -> bool {
        let mut voices = self.reach.voices.lock().unwrap();
        voices.retain(|v| v.sender().is_some());
        !voices.is_empty()
    }

    /// Who a background job may ask while it works: the owner on the app on
    /// their phone when it can be reached ([`PhoneAsker`]). `None` when the
    /// phone app cannot be reached, and the job then asks nobody.
    pub fn owner_asker(self: &Arc<Self>, from: FromRun) -> Option<Arc<dyn Asker>> {
        self.app_reachable().then(|| self.phone_asker(from))
    }

    /// The owner on the app on their phone, asked as `from`.
    pub(crate) fn phone_asker(self: &Arc<Self>, from: FromRun) -> Arc<dyn Asker> {
        Arc::new(PhoneAsker::new(self.clone(), from))
    }

    /// Whether the app on their phone can be reached now, from what was
    /// last read ([`Service::phone_app_count`]): a caller that cannot wait
    /// asks [`Service::has_phone_app`] first, which reads it once.
    pub(crate) fn app_reachable(&self) -> bool {
        self.get().filter(|vault| vault.is_unlocked()).is_some_and(|v| self.phone_app_count(&v) > 0)
    }

    /// Hand held updates to the voice sessions still open, once quiet hours
    /// are over. Called by the watch loop on every pass; cheap when nothing
    /// is held.
    ///
    /// Each update goes only to the sessions that were open when it was held
    /// and still are: one opened since -- at seven, say -- is not told what
    /// happened at three. Held updates go to a session one at a time, as they
    /// were held, so the session says how many there are ("A couple of
    /// updates:") rather than reading them as one. An update whose sessions
    /// have all ended is dropped, even while it is still quiet: "a session
    /// that has ended loses it". The thread has them.
    pub async fn release_held_updates(self: &Arc<Self>) {
        if self.reach.held.lock().unwrap().is_empty() {
            return;
        }
        let voices = self.open_voices();
        {
            let mut held = self.reach.held.lock().unwrap();
            held.retain(|h| voices.iter().any(|v| h.sessions.contains(&v.id)));
            if held.is_empty() {
                tracing::debug!("no voice session is left to hear the held updates");
                return;
            }
        }
        if self.quiet_now().await {
            return;
        }
        // Looked at again: one may have ended while the settings were read.
        let voices = self.open_voices();
        let released = std::mem::take(&mut *self.reach.held.lock().unwrap());
        for held in released {
            for voice in voices.iter().filter(|v| held.sessions.contains(&v.id)) {
                // A session that ended in the last moment: nothing to lose.
                if let Some(input) = voice.sender() {
                    let _ = input.send(VoiceInput::Update(held.spoken.clone()));
                }
            }
        }
    }
}

/// What an update says when it is said aloud: who it is from, then the words
/// without Markdown -- links as their words, nothing of code.
///
/// It leads with `from` ("Watch: CI on PR 412. It failed."), because a voice
/// has no lead line to say which watch "It failed." is about -- unless the
/// words already begin with it. An update that was only a picture is said as
/// who it is from.
pub(crate) fn spoken_text(from: &str, markdown: &str) -> String {
    let words = crate::speech::text::speakable(markdown);
    let who = crate::speech::text::speakable(from);
    let who = who.trim().trim_end_matches(['.', ':', ';', ',']).trim();
    if who.is_empty() || words.to_lowercase().starts_with(&who.to_lowercase()) {
        return if words.trim().is_empty() { who.to_string() } else { words };
    }
    if words.trim().is_empty() {
        return who.to_string();
    }
    format!("{who}. {words}")
}

/// The line the thread keeps: the model reads it next turn, so it says who it
/// is from and nothing else.
pub(crate) fn thread_line(from: &str, text: &str) -> String {
    format!("{from}: {}", text.trim())
}

/// The notices router's channel for one of [`Delivered::sent_to`]'s ways:
/// the notification is the desktop, and an update held for quiet hours is
/// kept for later, which the router calls the brief.
pub(crate) fn update_channel(way: &str) -> Option<Channel> {
    match way {
        "thread" => Some(Channel::Thread),
        "voice" => Some(Channel::Voice),
        "held" => Some(Channel::Brief),
        "call" => Some(Channel::Call),
        "phone" => Some(Channel::Push),
        "notification" => Some(Channel::Desktop),
        _ => None,
    }
}

/// What an update's notification says under its title: where the news is from,
/// never the news. The first where it went into the chat it was asked for in.
const IN_CHAT: &str = "From your chat. Open Jatayu to read it.";
const IN_WORK: &str = "From background work. Open Jatayu to read it.";

/// What an update's notification is headed. Its words stay off a lock
/// screen, so the title has to say that there is news, not only from whom.
fn update_title(from: &str) -> String {
    format!("News from {from}")
}

/// What an update is about, for a standing request that names it: who it is
/// from without the kind of job in front, so "keep me posted on the CI
/// watch" matches "Watch: CI on PR 412". The kinds are the words of
/// [`jatayu_core::JobKind::label`], which is how a job's updates are signed.
fn update_about(from: &str) -> &str {
    for kind in ["Watch", "Project", "Research", "Task", "Following"] {
        if let Some(rest) = from.strip_prefix(kind).and_then(|rest| rest.strip_prefix(':')) {
            return rest.trim();
        }
    }
    from.trim()
}

/// Whether `now` is in the quiet hours of `settings`. No settings: not.
pub(crate) fn is_quiet(settings: Option<&AgentSettings>, now: jiff::Timestamp) -> bool {
    settings.is_some_and(|s| s.quiet_hours.contains(&now.to_zoned(s.zone())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::Ctx;
    use crate::error::codes;
    use crate::events::{EventSink, Reach};
    use jatayu_core::{Conversation, MessageRole, QuietHours, Vault};
    use serde_json::json;
    use tokio::sync::mpsc::error::TryRecvError;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    // ---- the fakes ----------------------------------------------------------

    /// What the service said to the outside: notifications and changes.
    #[derive(Clone, Default)]
    struct Told {
        notifications: Arc<Mutex<Vec<Notification>>>,
        changes: Arc<Mutex<Vec<Change>>>,
    }

    impl EventSink for Told {
        fn notify(&self, notification: Notification) {
            self.notifications.lock().unwrap().push(notification);
        }
        fn changed(&self, change: Change) {
            self.changes.lock().unwrap().push(change);
        }
    }

    fn service() -> (Arc<Service>, Told) {
        let told = Told::default();
        let svc = Arc::new(Service::new());
        svc.set_events(Arc::new(told.clone()));
        (svc, told)
    }

    fn with_vault() -> (Arc<Service>, Arc<Vault>, Told, tempfile::TempDir) {
        let (svc, told) = service();
        let dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig {
                password: Some("correct horse battery staple".into()),
                kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
                ..Default::default()
            },
        )
        .unwrap();
        let vault = svc.set(vault);
        (svc, vault, told, dir)
    }

    /// A voice session as its transport has it: what the session would read,
    /// and the sender the transport keeps -- the registry holds only a weak
    /// one, so it is this that keeps the session registered.
    struct FakeSession {
        heard: UnboundedReceiver<VoiceInput>,
        _input: UnboundedSender<VoiceInput>,
    }

    impl FakeSession {
        fn try_recv(&mut self) -> Result<VoiceInput, TryRecvError> {
            self.heard.try_recv()
        }
    }

    fn open_voice(svc: &Arc<Service>, conversation: ConversationId) -> FakeSession {
        let (input, heard) = unbounded_channel();
        svc.register_voice(conversation, input.clone());
        FakeSession { heard, _input: input }
    }

    fn update(from: &str, text: &str) -> Update {
        Update {
            job: Some(JobId::new()),
            from: from.into(),
            text: text.into(),
            conversation: None,
            call_me: false,
        }
    }

    /// Quiet hours that began two hours ago and end in two, switched `enabled`.
    fn set_quiet_hours(vault: &Vault, enabled: bool) {
        let mut settings = vault.agent_settings().unwrap();
        let now = settings.now();
        let around = |seconds: i64| {
            let at = now.checked_add(jiff::SignedDuration::from_secs(seconds)).unwrap();
            at.strftime("%H:%M").to_string()
        };
        settings.quiet_hours = QuietHours { enabled, start: around(-7_200), end: around(7_200) };
        vault.save_agent_settings(&settings).unwrap();
    }

    // ---- the pure parts -----------------------------------------------------

    #[test]
    fn what_is_said_aloud_has_no_markdown() {
        let markdown = "**CI** [passed](https://ci.example.com/run/412) on `main`.\n\n\
                        - 12 checks\n- no failures\n\n```\nnpm test\n```\n\n\
                        See https://www.example.com/a/b.";
        assert_eq!(
            spoken_text("Watch: build", markdown),
            "Watch: build. CI passed on main. 12 checks. no failures. See example.com."
        );
    }

    #[test]
    fn what_is_said_aloud_leads_with_who_it_is_from_unless_it_already_does() {
        assert_eq!(
            spoken_text("Watch: CI on PR 412", "It failed."),
            "Watch: CI on PR 412. It failed."
        );
        // A name that ends in a stop does not get a second.
        assert_eq!(spoken_text("Project: Lisbon.", "Booked."), "Project: Lisbon. Booked.");
        assert_eq!(
            spoken_text("Watch: CI on PR 412", "Watch: CI on PR 412 failed."),
            "Watch: CI on PR 412 failed."
        );
        assert_eq!(spoken_text("CI on PR 412", "**ci on pr 412** failed."), "ci on pr 412 failed.");
    }

    #[test]
    fn an_update_that_is_all_markup_is_said_as_who_it_is_from() {
        let from = "Watch: CI on the main branch";
        assert_eq!(spoken_text(from, "![a chart](https://x.com/c.png)"), from);
    }

    #[test]
    fn the_thread_line_is_who_it_is_from_and_what_it_says() {
        assert_eq!(thread_line("Watch: CI", "Passed.\n"), "Watch: CI: Passed.");
    }

    #[test]
    fn quiet_hours_are_decided_by_the_clock_in_the_persons_zone() {
        let mut settings = AgentSettings {
            timezone: Some("UTC".into()),
            quiet_hours: QuietHours { enabled: true, start: "22:00".into(), end: "07:00".into() },
            ..AgentSettings::default()
        };
        let at = |text: &str| text.parse::<jiff::Timestamp>().unwrap();
        assert!(is_quiet(Some(&settings), at("2026-11-20T23:30:00Z")));
        assert!(is_quiet(Some(&settings), at("2026-11-21T06:59:00Z")));
        assert!(!is_quiet(Some(&settings), at("2026-11-21T07:00:00Z")));
        assert!(!is_quiet(Some(&settings), at("2026-11-20T12:00:00Z")));
        // The person's zone, not the machine's: it is 23:30 in UTC and 18:30 in New York.
        settings.timezone = Some("America/New_York".into());
        assert!(!is_quiet(Some(&settings), at("2026-11-20T23:30:00Z")));
        // Off is never quiet, and neither is not knowing.
        settings.quiet_hours.enabled = false;
        assert!(!is_quiet(Some(&settings), at("2026-11-21T03:00:00Z")));
        assert!(!is_quiet(None, at("2026-11-21T03:00:00Z")));
    }

    // ---- delivering ---------------------------------------------------------

    #[tokio::test]
    async fn an_update_with_nowhere_to_go_is_a_notification_saying_where_it_is_from() {
        let (svc, told) = service();
        let update = update("Watch: CI on PR 412", "It passed.");
        let job = update.job.unwrap();
        let delivered = svc.deliver_update(update).await;

        assert_eq!(delivered.sent_to, ["notification"]);
        assert!(delivered.reached());
        let notices = told.notifications.lock().unwrap();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "News from Watch: CI on PR 412");
        assert_eq!(
            notices[0].body.as_deref(),
            Some("From background work. Open Jatayu to read it."),
            "what it says may be drawn over a lock screen"
        );
        assert_eq!(notices[0].key, Some(format!("update:{job}")));
        assert!(matches!(notices[0].reach, Reach::User));
    }

    #[tokio::test]
    async fn an_open_voice_session_is_handed_it_to_say_without_markdown() {
        let (svc, told) = service();
        let mut heard = open_voice(&svc, ConversationId::new());
        assert!(svc.voice_session_open());
        let said = update("Watch: CI", "**It passed**, see [the run](https://x.dev/1).");
        let delivered = svc.deliver_update(said).await;

        assert_eq!(delivered.sent_to, ["voice"]);
        assert!(told.notifications.lock().unwrap().is_empty());
        match heard.try_recv() {
            Ok(VoiceInput::Update(text)) => assert_eq!(text, "Watch: CI. It passed, see the run."),
            other => panic!("the session was not handed the update: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_session_that_has_ended_is_not_counted() {
        let (svc, _told) = service();
        drop(open_voice(&svc, ConversationId::new()));
        assert!(!svc.voice_session_open());
        let delivered = svc.deliver_update(update("Watch: CI", "It passed.")).await;
        assert_eq!(delivered.sent_to, ["notification"]);
    }

    #[tokio::test]
    async fn the_thread_gets_a_system_line_and_so_does_the_session_in_another_conversation() {
        let (svc, vault, told, _dir) = with_vault();
        let (asked_in, talking_in) = (Conversation::new(), Conversation::new());
        vault.save_conversation(&asked_in).unwrap();
        vault.save_conversation(&talking_in).unwrap();
        let _heard = open_voice(&svc, talking_in.id);
        let mut update = update("Watch: CI", "It passed.");
        update.conversation = Some(asked_in.id);
        let delivered = svc.deliver_update(update).await;

        assert_eq!(delivered.sent_to, ["thread", "voice"]);
        for conversation in [&asked_in, &talking_in] {
            let lines = vault.messages(conversation.id).unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].role, MessageRole::System);
            assert_eq!(lines[0].content, "Watch: CI: It passed.");
        }
        let changes = told.changes.lock().unwrap();
        let mut told_of: Vec<_> = changes
            .iter()
            .filter(|c| matches!(c.kind, Kind::Conversation))
            .map(|c| (c.id.clone().unwrap(), c.origin.clone().unwrap()))
            .collect();
        told_of.sort();
        let mut want = vec![
            (asked_in.id.to_string(), "assistant".to_string()),
            (talking_in.id.to_string(), "assistant".to_string()),
        ];
        want.sort();
        assert_eq!(told_of, want);
    }

    #[tokio::test]
    async fn an_update_from_elsewhere_is_not_written_in_a_pinned_chat_but_is_still_said() {
        let (svc, vault, _told, _dir) = with_vault();
        let (asked_in, talking_in) = (Conversation::new(), Conversation::new());
        vault.save_conversation(&asked_in).unwrap();
        vault.save_conversation(&talking_in).unwrap();
        vault.pin_conversation(talking_in.id, "Fitness", "\u{1f3cb}").unwrap();
        let mut heard = open_voice(&svc, talking_in.id);
        let mut update = update("Watch: CI", "It passed.");
        update.conversation = Some(asked_in.id);
        let delivered = svc.deliver_update(update).await;

        assert_eq!(delivered.sent_to, ["thread", "voice"]);
        assert_eq!(vault.messages(asked_in.id).unwrap().len(), 1);
        assert!(vault.messages(talking_in.id).unwrap().is_empty());
        assert!(matches!(heard.try_recv(), Ok(VoiceInput::Update(_))));
    }

    #[tokio::test]
    async fn an_update_from_a_job_begun_in_a_pinned_chat_is_written_there() {
        let (svc, vault, _told, _dir) = with_vault();
        let asked_in = Conversation::new();
        vault.save_conversation(&asked_in).unwrap();
        vault.pin_conversation(asked_in.id, "Fitness", "\u{1f3cb}").unwrap();
        let _heard = open_voice(&svc, asked_in.id);
        let mut update = update("Watch: CI", "It passed.");
        update.conversation = Some(asked_in.id);
        let delivered = svc.deliver_update(update).await;

        assert_eq!(delivered.sent_to, ["thread", "voice"]);
        let lines = vault.messages(asked_in.id).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].content, "Watch: CI: It passed.");
    }

    #[tokio::test]
    async fn one_conversation_gets_one_line_and_a_deleted_one_none() {
        let (svc, vault, _told, _dir) = with_vault();
        let conversation = Conversation::new();
        vault.save_conversation(&conversation).unwrap();
        // The session is talking in the conversation the job was started in.
        let heard = open_voice(&svc, conversation.id);
        let mut said = update("Watch: CI", "It passed.");
        said.conversation = Some(conversation.id);
        svc.deliver_update(said).await;
        assert_eq!(vault.messages(conversation.id).unwrap().len(), 1);

        // The conversation it was started in is gone: nothing to write, and
        // nothing fails.
        drop(heard);
        let mut gone = update("Watch: CI", "It passed.");
        gone.conversation = Some(ConversationId::new());
        let delivered = svc.deliver_update(gone).await;
        assert_eq!(delivered.sent_to, ["notification"]);
        assert_eq!(vault.messages(conversation.id).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_chat_in_use_anywhere_is_not_deleted_and_the_others_are() {
        let (svc, vault, _told, _dir) = with_vault();
        let [talked, answered, idle] = std::array::from_fn(|_| {
            let chat = Conversation::new();
            vault.save_conversation(&chat).unwrap();
            chat.id
        });
        let call = open_voice(&svc, talked);
        let turn = svc.pending().start_turn(answered);
        let several = "delete_conversations";
        let ask = |name, args| svc.call(Ctx::local(), name, args);

        let gone = ask(several, json!({ "ids": [talked, answered, idle] })).await.unwrap();
        assert_eq!(gone, json!([idle]));
        let refused = ask(several, json!({ "ids": [talked, answered] })).await.unwrap_err();
        assert_eq!(refused.code, codes::BUSY);
        let refused = ask("delete_conversation", json!({ "id": talked })).await.unwrap_err();
        assert_eq!(refused.code, codes::BUSY);
        assert!(vault.conversation(talked).is_ok() && vault.conversation(answered).is_ok());

        drop((call, turn));
        let gone = ask(several, json!({ "ids": [talked, answered] })).await.unwrap();
        assert_eq!(gone, json!([talked, answered]));
    }

    #[tokio::test]
    async fn held_with_no_chat_still_leaves_something_in_sent_to() {
        // The worker marks an update delivered only when it reached
        // somewhere, so it is never left with nothing: held is not said, so
        // it is a banner too.
        let (svc, vault, told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let mut heard = open_voice(&svc, ConversationId::new());
        let delivered = svc.deliver_update(update("Watch: CI", "It passed.")).await;

        assert_eq!(delivered.sent_to, ["held", "notification"]);
        assert!(delivered.reached());
        assert!(heard.try_recv().is_err(), "nothing is said at night");
        {
            let held = svc.reach.held.lock().unwrap();
            assert_eq!(held.len(), 1);
            assert_eq!(held[0].spoken, "Watch: CI. It passed.");
            assert_eq!(held[0].sessions.len(), 1, "held for the session that was open");
        }
        assert_eq!(told.notifications.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn held_updates_are_said_once_quiet_hours_end_and_only_once() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let mut heard = open_voice(&svc, ConversationId::new());
        svc.deliver_update(update("Watch: CI", "First.")).await;
        svc.deliver_update(update("Watch: deploy", "Second.")).await;
        assert_eq!(svc.reach.held.lock().unwrap().len(), 2);

        // Still quiet: nothing.
        svc.release_held_updates().await;
        assert!(heard.try_recv().is_err());
        assert_eq!(svc.reach.held.lock().unwrap().len(), 2);

        set_quiet_hours(&vault, false);
        svc.release_held_updates().await;
        let mut said = Vec::new();
        while let Ok(VoiceInput::Update(text)) = heard.try_recv() {
            said.push(text);
        }
        assert_eq!(said, ["Watch: CI. First.", "Watch: deploy. Second."]);
        assert!(svc.reach.held.lock().unwrap().is_empty());
        svc.release_held_updates().await;
        assert!(heard.try_recv().is_err(), "not said twice");
    }

    #[tokio::test]
    async fn held_updates_are_lost_with_the_session_they_were_held_for() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let heard = open_voice(&svc, ConversationId::new());
        svc.deliver_update(update("Watch: CI", "It passed.")).await;
        assert_eq!(svc.reach.held.lock().unwrap().len(), 1);

        drop(heard);
        svc.release_held_updates().await;
        assert!(svc.reach.held.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_held_update_is_not_for_a_session_opened_after_it_was_held() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let mut early = open_voice(&svc, ConversationId::new());
        svc.deliver_update(update("Watch: CI", "At three.")).await;
        // Opened later in the night: it was not there for the first.
        let mut late = open_voice(&svc, ConversationId::new());
        svc.deliver_update(update("Watch: CI", "At four.")).await;

        set_quiet_hours(&vault, false);
        svc.release_held_updates().await;
        let said = |session: &mut FakeSession| {
            let mut got = Vec::new();
            while let Ok(VoiceInput::Update(text)) = session.try_recv() {
                got.push(text);
            }
            got
        };
        assert_eq!(said(&mut early), ["Watch: CI. At three.", "Watch: CI. At four."]);
        assert_eq!(said(&mut late), ["Watch: CI. At four."]);
    }

    #[tokio::test]
    async fn held_updates_are_not_dropped_by_a_cap() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let mut heard = open_voice(&svc, ConversationId::new());
        for n in 0..25 {
            svc.deliver_update(update("Watch: CI", &format!("Update {n}."))).await;
        }
        assert_eq!(svc.reach.held.lock().unwrap().len(), 25);
        set_quiet_hours(&vault, false);
        svc.release_held_updates().await;
        let mut count = 0;
        while let Ok(VoiceInput::Update(_)) = heard.try_recv() {
            count += 1;
        }
        assert_eq!(count, 25, "the session says how many there are, as it should");
    }

    #[tokio::test]
    async fn the_registry_does_not_keep_a_session_open() {
        // A transport that lets go of its input without stopping is how a
        // session ends: if the registry held a strong sender, it never would.
        let (svc, _told) = service();
        let (input, heard) = unbounded_channel::<VoiceInput>();
        svc.register_voice(ConversationId::new(), input.clone());
        assert!(svc.voice_session_open());
        drop(input);
        assert!(!svc.voice_session_open(), "nothing but the registry could send to it now");
        drop(heard);
    }

    async fn ringing(svc: &Arc<Service>) -> String {
        loop {
            if let Some(ring) = svc.ringing_calls().first() {
                return ring.id.clone();
            }
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn a_call_is_made_when_asked_for_and_picked_up_on_the_phone() {
        let (svc, _vault, told, _dir) = with_vault();
        let _apple = crate::push::testing::phone_app(&svc, 200).await;
        let conversation = ConversationId::new();
        let mut ring = update("Watch: CI", "**It passed.**");
        ring.call_me = true;
        ring.conversation = Some(conversation);
        let delivering = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.deliver_update(ring).await })
        };
        let id = ringing(&svc).await;
        let _heard = open_voice(&svc, conversation);
        svc.answer_call(&id).unwrap();
        let delivered = delivering.await.unwrap();
        assert_eq!(delivered.sent_to, ["call"]);
        assert!(told.notifications.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_call_declined_on_the_phone_falls_through_to_the_notification() {
        let (svc, _vault, told, _dir) = with_vault();
        let _apple = crate::push::testing::phone_app(&svc, 200).await;
        let mut ring = update("Watch: CI", "It passed.");
        ring.call_me = true;
        let delivering = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.deliver_update(ring).await })
        };
        let id = ringing(&svc).await;
        svc.decline_call(&id);
        let delivered = delivering.await.unwrap();
        assert_eq!(delivered.sent_to, ["notification"]);
        assert_eq!(told.notifications.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_call_no_phone_can_ring_falls_through_to_the_notification() {
        let (svc, _vault, told, _dir) = with_vault();
        let mut ring = update("Watch: CI", "It passed.");
        ring.call_me = true;
        let delivered = svc.deliver_update(ring).await;
        assert_eq!(delivered.sent_to, ["notification"]);
        assert_eq!(told.notifications.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn nobody_is_rung_while_a_voice_session_is_open() {
        let (svc, _vault, _told, _dir) = with_vault();
        let apple = crate::push::testing::phone_app(&svc, 200).await;
        let mut heard = open_voice(&svc, ConversationId::new());
        let mut ring = update("Watch: CI", "It passed.");
        ring.call_me = true;
        let delivered = svc.deliver_update(ring).await;

        assert_eq!(delivered.sent_to, ["voice"]);
        assert!(apple.titles().is_empty(), "no phone was rung");
        assert!(matches!(heard.try_recv(), Ok(VoiceInput::Update(_))));
    }

    #[tokio::test]
    async fn nobody_is_rung_in_quiet_hours() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let apple = crate::push::testing::phone_app(&svc, 200).await;
        let mut ring = update("Watch: CI", "It passed.");
        ring.call_me = true;
        let delivered = svc.deliver_update(ring).await;

        assert_eq!(delivered.sent_to, ["notification"]);
        assert!(apple.titles().is_empty(), "no phone was rung");
    }

    // ---- asking the owner ---------------------------------------------------

    #[tokio::test]
    async fn with_no_phone_app_a_job_asks_nobody() {
        let (svc, _vault, _told, _dir) = with_vault();
        let from = FromRun { routine: "Project: Lisbon".into(), conversation: None, job: None };
        assert!(svc.owner_asker(from).is_none());
    }

    #[tokio::test]
    async fn with_the_app_reachable_a_job_asks_the_phone() {
        let (svc, _vault, _told, _dir) = with_vault();
        let apple = crate::push::testing::phone_app(&svc, 200).await;
        let from = FromRun { routine: "Project: Lisbon".into(), conversation: None, job: None };
        let asker = svc.owner_asker(from).expect("the phone is somebody to ask");
        let mut asking = asker.ask("Which hotel?".into(), vec!["The red one".into()]);
        tokio::select! {
            _ = &mut asking => panic!("nobody answered on the phone"),
            () = tokio::time::sleep(std::time::Duration::from_secs(10)) => panic!("not asked"),
            () = async {
                while apple.sent().is_empty() {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            } => {}
        }
        assert_eq!(apple.titles(), ["Project: Lisbon has a question"]);
    }

    #[tokio::test]
    async fn with_the_app_reachable_an_update_is_a_push() {
        let (svc, _vault, _told, _dir) = with_vault();
        let apple = crate::push::testing::phone_app(&svc, 200).await;
        svc.deliver_update(update("Watch: CI", "It passed.")).await;
        crate::notices::run::pass(&svc).await;
        assert_eq!(apple.titles(), ["News from Watch: CI"]);
    }

    // ---- recorded as notices ------------------------------------------------

    /// What a notice's deliveries say: where, whether it got there, and why.
    fn went(notice: &Notice) -> Vec<(Channel, bool, String)> {
        notice.deliveries.iter().map(|d| (d.channel, d.ok, d.detail.clone())).collect()
    }

    /// The notices still open: what the router holds as current.
    fn open_notices(svc: &Arc<Service>) -> Vec<Notice> {
        svc.notices_now().into_iter().filter(|n| n.is_open()).collect()
    }

    #[test]
    fn an_update_is_about_its_jobs_title_without_the_kind_in_front() {
        assert_eq!(update_about("Watch: CI on PR 412"), "CI on PR 412");
        assert_eq!(update_about("Project: Lisbon in May"), "Lisbon in May");
        assert_eq!(update_about("Research: heat pumps"), "heat pumps");
        assert_eq!(update_about("A reminder"), "A reminder", "nothing to take off");
        assert_eq!(update_about("Watchtower: down"), "Watchtower: down", "only the whole word");
    }

    #[tokio::test]
    async fn an_update_that_became_a_notification_is_one_open_notice_on_the_desktop() {
        let (svc, told) = service();
        let said = update("Watch: CI", "It passed.");
        let job = said.job.unwrap();
        let delivered = svc.deliver_update(said).await;

        assert_eq!(delivered.sent_to, ["notification"]);
        assert_eq!(told.notifications.lock().unwrap().len(), 1, "one banner, as before");
        // The banner passed the router's sink under the same key, and the
        // update's own record replaced it.
        let open = open_notices(&svc);
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].source, "jobs");
        assert_eq!(open[0].key, Some(format!("update:{job}")));
        assert_eq!(open[0].text, "It passed.");
        assert_eq!(went(&open[0]), [(Channel::Desktop, true, String::new())]);
    }

    #[tokio::test]
    async fn an_update_held_for_quiet_hours_says_so_and_a_call_asked_for_is_urgent() {
        let (svc, vault, _told, _dir) = with_vault();
        set_quiet_hours(&vault, true);
        let _heard = open_voice(&svc, ConversationId::new());
        let mut said = update("Watch: CI", "It passed.");
        said.call_me = true;
        let delivered = svc.deliver_update(said).await;

        assert_eq!(delivered.sent_to, ["held", "notification"]);
        let open = open_notices(&svc);
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].urgency, Urgency::High, "the job asked to ring them");
        assert_eq!(
            went(&open[0]),
            [
                (Channel::Brief, true, "held for quiet hours".to_string()),
                (Channel::Desktop, true, String::new()),
            ]
        );
    }

    #[tokio::test]
    async fn a_call_picked_up_is_recorded_as_a_call() {
        let (svc, _vault, _told, _dir) = with_vault();
        let _apple = crate::push::testing::phone_app(&svc, 200).await;
        let conversation = ConversationId::new();
        let mut ring = update("Watch: CI", "It passed.");
        ring.call_me = true;
        ring.conversation = Some(conversation);
        let delivering = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.deliver_update(ring).await })
        };
        let id = ringing(&svc).await;
        let _heard = open_voice(&svc, conversation);
        svc.answer_call(&id).unwrap();
        assert_eq!(delivering.await.unwrap().sent_to, ["call"]);
        let notices = svc.notices_now();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].urgency, Urgency::High);
        assert_eq!(went(&notices[0]), [(Channel::Call, true, String::new())]);
    }
}
