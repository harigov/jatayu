//! Notices: everything the assistant tells the person, from any source,
//! through one router.
//!
//! See `docs/plans/notices.md`. A **source** -- mail, a reminder, a job, a
//! routine, the assistant's own outreach, a coding agent on a connection --
//! has something to say. What it says is a [`Notice`]: one translated line,
//! who it is from, how urgent it is, the answers it takes and where an
//! answer goes. The **router** (`jatayu_service::notices`) decides when and
//! where it reaches the person -- the desktop, the panel, their phone, a
//! voice session, a call, email -- from where they are ([`PersonNow`]), their
//! **standing requests** ("keep me informed about Paseo agents by voice until
//! voice mode ends"), whether they are **away**, and an interruption limit.
//!
//! # The promise that keeps this safe to switch on
//!
//! With no standing request, nobody away, and no new source switched on,
//! everything reaches the person exactly as it did before this module
//! existed. Today's delivery code is the router's **legacy** channel: a
//! notice a legacy path already delivered is only *recorded* (with where it
//! went), and the router adds a channel to it only when the person asked for
//! one. [`plan`] is where that rule lives.
//!
//! # Others' words
//!
//! What a source passes on -- a mail's snippet, an agent's question, a Slack
//! message -- is somebody else's writing. It can start a draft, never an
//! action: a notice's answers are acted on only when the person gives them.
//!
//! Everything here is plain data and pure rules, so it can be tested without
//! a vault, and read the same way by the service and the interface.

use crate::id::{AccountId, ConversationId, JobId, NoticeId, RoutineRunId};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

mod address;
mod asking;
mod route;
mod sources;
mod words;
pub use address::{
    CHANGES, RECENT, address_for_key, app_address, app_of_address, chat_address, item_address,
    with_from,
};
pub use asking::{ask_title, question_title};
pub use route::{
    Hold, PersonNow, Plan, auto_channel, end_of_day, matching_named_request, matching_request,
    next_escalation, phone_channel, plan, request_ends, tonight, urgency_of,
};
pub use sources::{SOURCES, SourceInfo, app_for_key, source, source_for_key, urgency_for};
use words::contains_words;
pub use words::{
    away_digest, clip, clip_saying_how_much, from_where, mail_text, normalize_words, own_words,
    plain, spoken_line, sure_enough,
};

/// The most notices the log keeps; the oldest go first.
pub const MAX_NOTICES_KEPT: usize = 500;

/// The most standing requests, active and ended, kept at once. Ended ones
/// are dropped first.
pub const MAX_STANDING: usize = 50;

/// How many times an hour the router may interrupt the person on its own
/// account -- a voice line, a phone notification, a call -- before it batches
/// what is not urgent. Today's legacy deliveries never count against it.
pub const DEFAULT_LIMIT_PER_HOUR: u32 = 8;

/// How long a must-reach notice waits on one channel before the next is
/// tried.
pub const ESCALATE_AFTER: SignedDuration = SignedDuration::from_mins(10);

/// How many times a must-reach notice is tried on one channel that did not
/// take it -- a call nobody picked up, a push that did not reach the phone --
/// before [`next_escalation`] moves on past it. Without a limit an unanswered
/// call would ring again every [`ESCALATE_AFTER`] until somebody looked.
pub const ESCALATION_TRIES: usize = 2;

/// How long a batch of held notices waits before it is sent as one.
pub const BATCH_EVERY: SignedDuration = SignedDuration::from_mins(15);

/// How sure a recogniser must be (a probability, 0 to 1) before the
/// person's spoken words are passed on without being read back. Below it,
/// Jatayu says what it heard and waits for a yes. Not calibrated against a
/// real model yet -- see `docs/plans/notices.md`, "Heard right".
pub const MIN_HEARD_CONFIDENCE: f32 = 0.55;

/// The longest a notice's one line may be, in characters.
pub const MAX_TEXT_CHARS: usize = 400;

/// The longest a notice's detail may be, in characters.
pub const MAX_DETAIL_CHARS: usize = 4_000;

/// What a notification says under its title when there is nothing of ours to
/// add and its own words are not shown: see [`Notice::lock_words`].
pub const LOCK_WORDS: &str = "Open Jatayu to read this.";

/// Associated data the person's half is sealed under.
pub fn settings_aad() -> Vec<u8> {
    b"jatayu.notice-settings.v1".to_vec()
}

/// Associated data the log half is sealed under.
pub fn log_aad() -> Vec<u8> {
    b"jatayu.notice-log.v1".to_vec()
}

// ── A notice ─────────────────────────────────────────────────────────────

/// How much a notice matters, which decides how hard the router tries.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Urgency {
    /// Good to know, never worth an interruption: held for a batch, the
    /// brief, or "while you were out".
    Low,
    /// Worth telling now when the person asked to hear about it, or batched.
    #[default]
    Normal,
    /// Needs them: a question, a decision, something stuck.
    High,
    /// Must reach them: escalates from one channel to the next until it is
    /// answered or seen.
    Critical,
}

impl Urgency {
    pub fn as_str(self) -> &'static str {
        match self {
            Urgency::Low => "low",
            Urgency::Normal => "normal",
            Urgency::High => "high",
            Urgency::Critical => "critical",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Urgency::Low),
            "normal" | "medium" => Some(Urgency::Normal),
            "high" => Some(Urgency::High),
            "critical" | "must-reach" | "must_reach" | "must reach" => Some(Urgency::Critical),
            _ => None,
        }
    }
}

/// Where a notice can reach the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    /// A line in a conversation the assistant keeps: a job's, a voice
    /// session's. A record, never counted as "told".
    Thread,
    /// A desktop notification: a toast or a banner, as the window decides.
    Desktop,
    /// A card on the desktop's panel, with the answers as buttons.
    Panel,
    /// Said aloud in a voice session that is open, at its next pause.
    Voice,
    /// A call to the person's phone.
    Call,
    /// A mail to the person's own address.
    Email,
    /// Kept for the brief, a batch, or "while you were out".
    Brief,
    /// A notification on a phone (or a browser) that has the web app on
    /// its home screen and asked for Jatayu's notifications: an encrypted
    /// push through Apple's or Google's push service, or a phone app push.
    /// Last in the list so the order the rest are stored and shown in is
    /// unchanged. Stored records that called this channel "chat" still read
    /// as this.
    #[serde(alias = "chat")]
    Push,
}

impl Channel {
    pub const ALL: [Channel; 8] = [
        Channel::Thread,
        Channel::Desktop,
        Channel::Panel,
        Channel::Voice,
        Channel::Call,
        Channel::Email,
        Channel::Brief,
        Channel::Push,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Thread => "thread",
            Channel::Desktop => "desktop",
            Channel::Panel => "panel",
            Channel::Voice => "voice",
            Channel::Call => "call",
            Channel::Email => "email",
            Channel::Brief => "brief",
            Channel::Push => "push",
        }
    }

    /// The channel a person or a model named, loosely: "by voice", "on my
    /// phone", "text me", "call me", "on the desktop". The little words
    /// around the name ("by", "on", "in", "my", "the", a trailing "me") are
    /// let go, so a model passing the person's phrase on still lands.
    pub fn parse(s: &str) -> Option<Self> {
        let lower = s.trim().to_lowercase();
        let mut words: Vec<&str> = lower
            .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
            .filter(|w| !w.is_empty())
            .collect();
        const LEADING: &[&str] =
            &["by", "on", "in", "into", "via", "over", "through", "to", "my", "the", "a", "your"];
        while words.first().is_some_and(|w| LEADING.contains(w)) {
            words.remove(0);
        }
        while words.last() == Some(&"me") {
            words.pop();
        }
        match words.join(" ").as_str() {
            "thread" => Some(Channel::Thread),
            "desktop" | "computer" | "notification" | "notifications" | "screen" | "popup"
            | "pop up" | "banner" | "toast" => Some(Channel::Desktop),
            "panel" | "card" => Some(Channel::Panel),
            // "On my phone" is whichever way their phone is reached: a
            // request naming it lands by email when no phone has the app's
            // notifications but a mail account is set (see `phone_stand_in`).
            "chat"
            | "message"
            | "messages"
            | "text"
            | "texts"
            | "text message"
            | "dm"
            | "phone"
            | "push"
            | "push notification"
            | "push notifications"
            | "phone notification"
            | "phone notifications"
            | "app" => Some(Channel::Push),
            "voice" | "voice mode" | "voice session" | "speech" | "aloud" | "out loud"
            | "spoken" => Some(Channel::Voice),
            "call" | "calls" | "ring" | "phone call" => Some(Channel::Call),
            "email" | "e mail" | "mail" => Some(Channel::Email),
            "brief" | "briefing" | "digest" | "later" => Some(Channel::Brief),
            _ => None,
        }
    }

    /// Whether reaching the person here interrupts them, and so counts
    /// against [`NoticeSettings::limit_per_hour`]. An email does: it lands on
    /// their phone like any notification.
    pub fn interrupts(self) -> bool {
        matches!(
            self,
            Channel::Voice | Channel::Call | Channel::Panel | Channel::Push | Channel::Email
        )
    }

    /// Whether this channel can carry `notice` at all, wherever the person
    /// is: the panel takes only a notice with answers to press -- a card
    /// with nothing on it is a notification, and the desktop has those. Email
    /// does not take word of a mail that could not be sent (`mail-send:`): it
    /// would go out through the account that is failing, and its own failure
    /// would raise another such notice.
    pub fn carries(self, notice: &Notice) -> bool {
        match self {
            Channel::Panel => !notice.answers.is_empty(),
            Channel::Email => {
                !notice.key.as_deref().is_some_and(|key| key.starts_with("mail-send:"))
            }
            _ => true,
        }
    }
}

/// Where a notice stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NoticeState {
    /// Told, or still to be told; an answer is still welcome.
    #[default]
    Open,
    /// The person answered it. See [`Notice::answer`].
    Answered,
    /// What it was about is over: the agent's question was answered in
    /// Paseo, the outage ended.
    Resolved,
    /// Its source took it back: nobody needs an answer any more.
    Withdrawn,
    /// Its deadline or expiry passed with no answer.
    Expired,
}

impl NoticeState {
    pub fn is_open(self) -> bool {
        self == NoticeState::Open
    }
}

/// One answer a notice takes: what a button says, and what the reply action
/// is handed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoticeAnswer {
    pub label: String,
    pub value: String,
}

impl NoticeAnswer {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: value.into() }
    }
}

/// What kind of answer a helper's notice takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HelperAsk {
    /// It wants permission to do something: allow or deny.
    Permission,
    /// It asked a question with options.
    Question,
    /// Nothing pending: any answer is words passed on to it.
    Words,
}

/// Where an answer to a notice goes. Data, not a closure, so it survives a
/// restart and can be shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Reply {
    /// Nothing to answer.
    #[default]
    None,
    /// A helper on a connection: answer its permission request or question,
    /// or pass the person's words on. `helper` is the service's own id for
    /// it; `request` the pending request's id, for a permission or question.
    Helper { connection: String, helper: String, ask: HelperAsk, request: Option<String> },
    /// Helpers that stopped when their service went down: carry on, start
    /// again, or leave them. Nothing happens without an answer.
    Recover { connection: String, helpers: Vec<String> },
    /// Carry on in a conversation: an answer is the person's next message
    /// there.
    Conversation { conversation: ConversationId },
    /// A turn about a job: an answer is a message about it.
    Job { job: JobId },
    /// A question a running turn is waiting on. Answered through its own
    /// path (the confirmation card, the phone app's question); recorded here.
    Question { id: String },
    /// A question a running turn is waiting on, put to the person as this
    /// notice: answering the notice is the answer. `words` says one of their
    /// own is taken too, not only the answers on it. See
    /// `docs/plans/phone-notifications.md`.
    Ask { id: String, words: bool },
}

impl Reply {
    pub fn is_none(&self) -> bool {
        matches!(self, Reply::None)
    }
}

/// One attempt to reach the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoticeDelivery {
    pub channel: Channel,
    pub at: Timestamp,
    pub ok: bool,
    /// What came of it, in a few words: "held for quiet hours", "no phone".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// How the person answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoticeAnswered {
    pub value: String,
    pub by: Channel,
    pub at: Timestamp,
    /// What the reply action said came of it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outcome: String,
}

/// Something the assistant tells the person, or holds to tell them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: NoticeId,
    /// Which source it came from: a key of [`SOURCES`].
    pub source: String,
    /// What within the source it is about, for a standing request that
    /// names one: a helper's spoken name, a routine's name, a sender. Empty
    /// for none. On one the router made of several (a batch, "while you were
    /// out"), where they came from ([`from_where`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// Who or where it is from, short: "Paseo · brave chipmunk". Safe on a
    /// lock screen.
    pub title: String,
    /// The one line, in plain words, written to be heard as well as read.
    pub text: String,
    /// More, for "tell me more": the source's own words where it has them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    pub urgency: Urgency,
    /// The answers it takes. Empty for news.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<NoticeAnswer>,
    /// The answer Jatayu would pick, an index into `answers`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<usize>,
    #[serde(default, skip_serializing_if = "Reply::is_none")]
    pub reply: Reply,
    /// Identity for something that can recur, so the newer notice replaces
    /// the older: `helpers:<connection>:<helper>:<request>`, `mail:<id>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The scope (`jatayu_service::ctx::Scope::as_str`) a reader must hold
    /// to be shown it: `mail` for a mail's notice. `None` means only a
    /// reader holding every scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// When somebody stops waiting for an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<Timestamp>,
    /// When it stops mattering at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    #[serde(default)]
    pub state: NoticeState,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Every attempt to reach the person, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deliveries: Vec<NoticeDelivery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<NoticeAnswered>,
    /// The job it is about, if any: a message about the notice then
    /// carries on as a turn about the job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<JobId>,
    /// It says something went wrong, whatever its urgency: Activity lists it
    /// among what failed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
    /// The routine's run it is about, if any: Activity draws it on that run's
    /// row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RoutineRunId>,
    /// The conversation it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationId>,
    /// Where a tap on it goes, when that is neither its conversation nor what
    /// its key names: an address of the app's own, see [`Notice::address`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
    /// Delivered by today's own path, which the router only records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
    /// Waiting for a later moment: a batch, the brief, the person's return.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// The person has looked at it in the interface.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen: bool,
}

impl Notice {
    /// An open notice, made now.
    pub fn new(
        source: impl Into<String>,
        title: impl Into<String>,
        text: impl Into<String>,
        urgency: Urgency,
        now: Timestamp,
    ) -> Self {
        Self {
            id: NoticeId::new(),
            source: source.into(),
            about: String::new(),
            title: clip(title.into().trim(), 200),
            text: clip(text.into().trim(), MAX_TEXT_CHARS),
            detail: String::new(),
            urgency,
            answers: Vec::new(),
            recommended: None,
            reply: Reply::None,
            key: None,
            domain: None,
            deadline: None,
            expires_at: None,
            state: NoticeState::Open,
            created_at: now,
            updated_at: now,
            deliveries: Vec::new(),
            answer: None,
            job: None,
            failed: false,
            run: None,
            conversation: None,
            opens: None,
            legacy: false,
            held: false,
            seen: false,
        }
    }

    pub fn with_about(mut self, about: impl Into<String>) -> Self {
        self.about = clip(about.into().trim(), 200);
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = clip(detail.into().trim(), MAX_DETAIL_CHARS);
        self
    }

    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn with_domain(mut self, domain: Option<&str>) -> Self {
        self.domain = domain.map(str::to_string);
        self
    }

    /// The answers it takes, and which Jatayu would pick.
    pub fn with_answers(mut self, answers: Vec<NoticeAnswer>, recommended: Option<usize>) -> Self {
        self.recommended = recommended.filter(|i| *i < answers.len());
        self.answers = answers;
        self
    }

    pub fn with_reply(mut self, reply: Reply) -> Self {
        self.reply = reply;
        self
    }

    pub fn with_job(mut self, job: Option<JobId>) -> Self {
        self.job = job;
        self
    }

    pub fn with_conversation(mut self, conversation: Option<ConversationId>) -> Self {
        self.conversation = conversation;
        self
    }

    /// Where a tap on it goes: one of [`address_for_key`]'s addresses.
    pub fn with_opens(mut self, address: impl Into<String>) -> Self {
        self.opens = Some(address.into());
        self
    }

    pub fn with_deadline(mut self, deadline: Option<Timestamp>) -> Self {
        self.deadline = deadline;
        self
    }

    pub fn is_open(&self) -> bool {
        self.state.is_open()
    }

    /// Open and asking for an answer: what "what needs me?" lists. One with
    /// answers to pick from, or one that matters that much (high or
    /// critical).
    ///
    /// Except a plain desktop notification today's path already showed
    /// (legacy, with nowhere for an answer to go): a calendar reminder or a
    /// medication's is high by its source's default and is never settled
    /// by anyone, so counting it would leave every one of them in "needs
    /// you" for good. A legacy notice that takes an answer -- a question a
    /// turn waits on -- still counts.
    pub fn needs_answer(&self) -> bool {
        if !self.is_open() {
            return false;
        }
        if !self.answers.is_empty() {
            return true;
        }
        self.urgency >= Urgency::High && !(self.legacy && self.reply.is_none())
    }

    /// What a lock screen says where its words are not shown: a phrase of
    /// ours, never the content's, and never empty. A notification with an
    /// empty body may be left showing what the relay sent in its place.
    pub fn lock_words(&self) -> &'static str {
        if self.asks() {
            return "Needs your answer.";
        }
        match self.source.as_str() {
            "mail" | "mail-waiting" => "New message.",
            "reminders" => "Reminder.",
            _ => LOCK_WORDS,
        }
    }

    /// The answer Jatayu would pick, if it has one.
    pub fn recommended_answer(&self) -> Option<&NoticeAnswer> {
        self.recommended.and_then(|i| self.answers.get(i))
    }

    /// Find one of its answers by what somebody said or pressed: a label or
    /// a value, ignoring case and punctuation.
    pub fn answer_named(&self, said: &str) -> Option<&NoticeAnswer> {
        let said = normalize_words(said);
        if said.is_empty() {
            return None;
        }
        self.answers
            .iter()
            .find(|a| normalize_words(&a.label) == said || normalize_words(&a.value) == said)
    }

    /// Record an attempt to reach the person.
    pub fn delivered(
        &mut self,
        channel: Channel,
        ok: bool,
        detail: impl Into<String>,
        at: Timestamp,
    ) {
        self.deliveries.push(NoticeDelivery { channel, at, ok, detail: detail.into() });
        self.updated_at = at;
    }

    /// Whether it has reached the person anywhere that counts as telling
    /// them (a thread line does not).
    pub fn reached(&self) -> bool {
        self.deliveries
            .iter()
            .any(|d| d.ok && d.channel != Channel::Thread && d.channel != Channel::Brief)
    }
}

// ── The log ──────────────────────────────────────────────────────────────

/// Every notice the router has seen lately, newest last. The state half of
/// the notices row.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoticeLog {
    #[serde(default)]
    pub notices: Vec<Notice>,
}

impl NoticeLog {
    /// Add `notice`. An open notice with the same key is replaced by it: the
    /// older one is marked resolved, no longer held for a batch, and keeps
    /// its history. The same notice pushed again (by id) takes its own place
    /// rather than a second one: the log the vault had and the one recorded
    /// since an unlock are merged this way.
    ///
    /// Keeps at most [`MAX_NOTICES_KEPT`]. The oldest that no longer asks
    /// for an answer go first, so a question still waiting is not pushed
    /// out by a busy day's mail; only a log of nothing but such questions
    /// drops its oldest.
    pub fn push(&mut self, notice: Notice) {
        if let Some(key) = notice.key.as_deref() {
            for older in self.notices.iter_mut() {
                if older.is_open() && older.key.as_deref() == Some(key) && older.id != notice.id {
                    older.state = NoticeState::Resolved;
                    older.held = false;
                    older.updated_at = notice.created_at;
                }
            }
        }
        match self.notices.iter_mut().find(|n| n.id == notice.id) {
            Some(same) => *same = notice,
            None => self.notices.push(notice),
        }
        while self.notices.len() > MAX_NOTICES_KEPT {
            let drop = self.notices.iter().position(|n| !n.needs_answer()).unwrap_or(0);
            self.notices.remove(drop);
        }
    }

    pub fn get(&self, id: NoticeId) -> Option<&Notice> {
        self.notices.iter().find(|n| n.id == id)
    }

    pub fn get_mut(&mut self, id: NoticeId) -> Option<&mut Notice> {
        self.notices.iter_mut().find(|n| n.id == id)
    }

    /// The newest open notice with `key`.
    pub fn open_with_key(&self, key: &str) -> Option<&Notice> {
        self.notices.iter().rev().find(|n| n.is_open() && n.key.as_deref() == Some(key))
    }

    pub fn open_with_key_mut(&mut self, key: &str) -> Option<&mut Notice> {
        self.notices.iter_mut().rev().find(|n| n.is_open() && n.key.as_deref() == Some(key))
    }

    /// Open notices asking for an answer, most urgent first, then newest.
    pub fn needing_answer(&self) -> Vec<&Notice> {
        let mut out: Vec<&Notice> = self.notices.iter().filter(|n| n.needs_answer()).collect();
        out.sort_by(|a, b| b.urgency.cmp(&a.urgency).then(b.created_at.cmp(&a.created_at)));
        out
    }

    /// Mark open notices whose deadline or expiry has passed as expired, and
    /// no longer held: a batch sent later must not carry what stopped
    /// mattering. Answers how many changed.
    pub fn expire(&mut self, now: Timestamp) -> usize {
        let mut changed = 0;
        for n in self.notices.iter_mut().filter(|n| n.is_open()) {
            let past =
                n.deadline.is_some_and(|d| d <= now) || n.expires_at.is_some_and(|e| e <= now);
            if past {
                n.state = NoticeState::Expired;
                n.held = false;
                n.updated_at = now;
                changed += 1;
            }
        }
        changed
    }
}

// ── The person's half ────────────────────────────────────────────────────

/// When a standing request ends on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Until {
    /// Until the person says stop.
    Stop,
    /// Until the end of their day: the start of their night (quiet hours,
    /// or 22:00 when those are off). The moment is worked out when the
    /// request is made and kept in [`StandingRequest::ends_at`]; see
    /// [`end_of_day`].
    EndOfDay,
    /// Until the voice session open when it was made ends. With none open,
    /// ends at once.
    VoiceEnds,
    /// Until they are back at their desk.
    BackAtDesk,
    /// Until a time.
    At { at: Timestamp },
}

impl Until {
    /// "until you end voice mode", for saying it back. A time is said on
    /// the person's clock in `zone`, against `now`: "until 23:00" today,
    /// "until tomorrow 09:00", "until Fri 4 Dec, 09:00" further off.
    pub fn in_words_for(&self, zone: &TimeZone, now: Timestamp) -> String {
        match self {
            Until::At { at } => format!("until {}", clock_words(*at, zone, now)),
            other => other.in_words(),
        }
    }

    /// [`Until::in_words_for`] for a caller with no zone at hand: a time is
    /// said in UTC with its day ("until Thu 3 Dec, 23:00 UTC") -- readable,
    /// never the stored timestamp, but not on the person's clock. Anything
    /// the person hears should come from [`Until::in_words_for`].
    pub fn in_words(&self) -> String {
        match self {
            Until::Stop => "until you stop it".into(),
            Until::EndOfDay => "until the end of your day".into(),
            Until::VoiceEnds => "until you end voice mode".into(),
            Until::BackAtDesk => "until you're back at your desk".into(),
            Until::At { at } => {
                format!("until {} UTC", at.to_zoned(TimeZone::UTC).strftime("%a, %b %-d, %H:%M"))
            }
        }
    }
}

/// When `at` is on the person's clock in `zone`, said against `now`:
/// "23:00" today, "tomorrow 09:00", else the day as well ("Fri 4 Dec,
/// 09:00", with the year when it is not this one) -- the words the notices
/// tools use for a time.
fn clock_words(at: Timestamp, zone: &TimeZone, now: Timestamp) -> String {
    let local = at.to_zoned(zone.clone());
    let today = now.to_zoned(zone.clone()).date();
    let time = local.strftime("%H:%M").to_string();
    if local.date() == today {
        time
    } else if today.tomorrow().is_ok_and(|d| d == local.date()) {
        format!("tomorrow {time}")
    } else if local.year() == today.year() {
        local.strftime("%a, %b %-d, %H:%M").to_string()
    } else {
        local.strftime("%a, %b %-d, %Y, %H:%M").to_string()
    }
}

/// Something the person asked for that keeps holding: "keep me informed
/// about Paseo agents by voice until voice mode ends".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StandingRequest {
    /// A UUID, as a string.
    pub id: String,
    /// A key of [`SOURCES`]; `"*"` for every source.
    pub source: String,
    /// Narrower than the source: a helper's name, a sender. Matched as words
    /// within the notice's [`Notice::about`]. Empty for all of it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// Where to reach them; `None` lets the router choose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
    /// Raise or lower how much the source matters while this holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urgency: Option<Urgency>,
    pub until: Until,
    /// For [`Until::EndOfDay`]: the moment that day ends, resolved from the
    /// person's night when the request was made ([`end_of_day`]). Kept so
    /// the list can say when, and so a later change to quiet hours does not
    /// stretch or cut short a request made before it. `None` for every
    /// other `until`, and for an end-of-day request saved before this was
    /// kept, which falls back to [`PersonNow::end_of_day`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<Timestamp>,
    /// What the person said, as they said it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    /// Why it ended: "voice mode ended", "you asked me to stop".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ended_why: String,
}

impl StandingRequest {
    pub fn new(
        source: impl Into<String>,
        about: impl Into<String>,
        channel: Option<Channel>,
        urgency: Option<Urgency>,
        until: Until,
        said: impl Into<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            source: source.into().trim().to_string(),
            about: clip(about.into().trim(), 200),
            channel,
            urgency,
            until,
            ends_at: None,
            said: clip(said.into().trim(), 500),
            created_at: now,
            ended_at: None,
            ended_why: String::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.ended_at.is_none()
    }

    pub fn end(&mut self, why: impl Into<String>, now: Timestamp) {
        if self.ended_at.is_none() {
            self.ended_at = Some(now);
            self.ended_why = why.into();
        }
    }

    /// "Paseo agents, by voice, until you end voice mode": for saying it
    /// back and for the list, with a time on the person's clock in `zone`
    /// ([`Until::in_words_for`]).
    pub fn in_words_for(&self, zone: &TimeZone, now: Timestamp) -> String {
        self.words_until(self.until.in_words_for(zone, now))
    }

    /// [`StandingRequest::in_words_for`] for a caller with no zone at hand:
    /// a time is said in UTC ([`Until::in_words`]). Anything the person
    /// hears or reads should come from [`StandingRequest::in_words_for`].
    pub fn in_words(&self) -> String {
        self.words_until(self.until.in_words())
    }

    /// What and how, then `until` as already put in words.
    fn words_until(&self, until: String) -> String {
        let what = match source(&self.source) {
            Some(info) if self.about.is_empty() => info.name.to_string(),
            Some(info) => format!("{} ({})", info.name, self.about),
            None if self.source == "*" => "everything".to_string(),
            None => self.source.clone(),
        };
        let how = match self.channel {
            Some(Channel::Voice) => "by voice".to_string(),
            Some(Channel::Call) => "by calling you".to_string(),
            Some(Channel::Desktop) => "on the desktop".to_string(),
            Some(Channel::Panel) => "in the mini window".to_string(),
            Some(Channel::Email) => "by email".to_string(),
            Some(Channel::Brief) => "in your brief".to_string(),
            Some(Channel::Thread) => "in the chat".to_string(),
            Some(Channel::Push) => "on your phone".to_string(),
            None => "wherever you are".to_string(),
        };
        format!("{what}, {how}, {until}")
    }
}

/// The person is away: "I'm out until 3".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Away {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    pub since: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
}

/// The person's choice for one source, at any time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SourcePref {
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urgency: Option<Urgency>,
    /// Where it should reach them when the router chooses; `None` = auto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
    /// The router adds nothing for this source (today's own delivery still
    /// happens).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

/// The person's half of the notices row: what they asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoticeSettings {
    #[serde(default)]
    pub standing: Vec<StandingRequest>,
    #[serde(default)]
    pub prefs: Vec<SourcePref>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Away>,
    /// Interruptions an hour the router may make on its own account before
    /// it batches what is not urgent. Zero: no limit.
    #[serde(default = "default_limit")]
    pub limit_per_hour: u32,
    /// The mail account a notice is emailed from, to that account's own
    /// address, when it is to go by email. `None`: notices are never emailed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_from: Option<AccountId>,
}

fn default_limit() -> u32 {
    DEFAULT_LIMIT_PER_HOUR
}

impl Default for NoticeSettings {
    fn default() -> Self {
        Self {
            standing: Vec::new(),
            prefs: Vec::new(),
            away: None,
            limit_per_hour: DEFAULT_LIMIT_PER_HOUR,
            email_from: None,
        }
    }
}

impl NoticeSettings {
    /// The standing requests that still hold, newest first.
    pub fn active(&self) -> Vec<&StandingRequest> {
        let mut out: Vec<&StandingRequest> =
            self.standing.iter().filter(|r| r.is_active()).collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.created_at));
        out
    }

    /// Add `request`, keeping at most [`MAX_STANDING`] (ended ones go first,
    /// oldest first).
    pub fn add(&mut self, request: StandingRequest) {
        self.standing.push(request);
        while self.standing.len() > MAX_STANDING {
            match self.standing.iter().position(|r| !r.is_active()) {
                Some(i) => {
                    self.standing.remove(i);
                }
                None => {
                    self.standing.remove(0);
                }
            }
        }
    }

    pub fn pref(&self, source: &str) -> Option<&SourcePref> {
        self.prefs.iter().find(|p| p.source == source)
    }

    pub fn is_away(&self, now: Timestamp) -> bool {
        self.away.as_ref().is_some_and(|a| a.until.is_none_or(|u| now < u))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentSettings, QuietHours};
    use Channel::{Call, Desktop, Email, Panel, Push, Thread, Voice};
    use Urgency::{Critical, High, Low, Normal};

    pub(super) fn now() -> Timestamp {
        "2026-12-03T15:00:00Z".parse().unwrap()
    }

    pub(super) fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    pub(super) fn mins(n: i64) -> SignedDuration {
        SignedDuration::from_mins(n)
    }

    pub(super) fn notice(source: &str, urgency: Urgency) -> Notice {
        Notice::new(source, "Title", "Something happened.", urgency, now())
    }

    pub(super) fn asking(source: &str, urgency: Urgency) -> Notice {
        notice(source, urgency).with_answers(
            vec![NoticeAnswer::new("Allow", "allow"), NoticeAnswer::new("Deny", "deny")],
            Some(0),
        )
    }

    pub(super) fn nowhere() -> PersonNow {
        PersonNow::nowhere(now())
    }

    pub(super) fn with(change: impl FnOnce(&mut PersonNow)) -> PersonNow {
        let mut person = nowhere();
        change(&mut person);
        person
    }

    pub(super) fn phone_ready() -> PersonNow {
        with(|p| p.phone = true)
    }

    pub(super) fn request(
        source: &str,
        about: &str,
        channel: Option<Channel>,
        made: Timestamp,
    ) -> StandingRequest {
        StandingRequest::new(source, about, channel, None, Until::Stop, "", made)
    }

    pub(super) fn settings_with(requests: Vec<StandingRequest>) -> NoticeSettings {
        let mut settings = NoticeSettings::default();
        for r in requests {
            settings.add(r);
        }
        settings
    }

    pub(super) fn away_settings() -> NoticeSettings {
        NoticeSettings {
            away: Some(Away {
                said: "out for a hike".into(),
                since: now() - mins(30),
                until: None,
            }),
            ..NoticeSettings::default()
        }
    }

    pub(super) fn pref(
        source: &str,
        urgency: Option<Urgency>,
        channel: Option<Channel>,
    ) -> SourcePref {
        SourcePref { source: source.into(), urgency, channel, muted: false }
    }

    // ── Names ──

    #[test]
    fn urgency_and_channel_names_read_back() {
        for u in [Low, Normal, High, Critical] {
            assert_eq!(Urgency::parse(u.as_str()), Some(u));
        }
        assert_eq!(Urgency::parse(" Must reach "), Some(Critical));
        assert_eq!(Urgency::parse("whenever"), None);
        for c in Channel::ALL {
            assert_eq!(Channel::parse(c.as_str()), Some(c));
        }
    }

    #[test]
    fn a_channel_is_read_from_how_people_say_it() {
        assert_eq!(Channel::parse("by voice"), Some(Voice));
        assert_eq!(Channel::parse("on my phone"), Some(Push));
        assert_eq!(Channel::parse("push notifications"), Some(Push));
        assert_eq!(Channel::parse("Text me"), Some(Push));
        assert_eq!(Channel::parse("chat"), Some(Push));
        assert_eq!(Channel::parse("matrix"), None);
        assert_eq!(Channel::parse("element"), None);
        assert_eq!(Channel::parse("call me"), Some(Call));
        assert_eq!(Channel::parse("on the desktop"), Some(Desktop));
        assert_eq!(Channel::parse("out loud"), Some(Voice));
        assert_eq!(Channel::parse("in voice mode"), Some(Voice));
        assert_eq!(Channel::parse("in my brief"), Some(Channel::Brief));
        assert_eq!(Channel::parse("e-mail me"), Some(Email));
        assert_eq!(Channel::parse("by pigeon"), None);
        assert_eq!(Channel::parse("on"), None);
        assert_eq!(Channel::parse(""), None);
    }

    #[test]
    fn only_channels_that_reach_the_person_count_as_interruptions() {
        let interrupting: Vec<Channel> =
            Channel::ALL.into_iter().filter(|c| c.interrupts()).collect();
        assert_eq!(interrupting, vec![Panel, Voice, Call, Email, Push]);
    }

    #[test]
    fn a_stored_chat_channel_reads_as_a_push() {
        let channel: Channel = serde_json::from_str("\"chat\"").unwrap();
        assert_eq!(channel, Push);
        assert_eq!(serde_json::to_string(&Push).unwrap(), "\"push\"");
    }

    // ── A notice ──

    #[test]
    fn every_source_has_something_of_ours_to_say_on_a_lock_screen() {
        for info in SOURCES {
            let words = notice(info.key, Normal).lock_words();
            assert!(!words.is_empty(), "{}", info.key);
            assert_eq!(asking(info.key, Normal).lock_words(), "Needs your answer.");
        }
        assert_eq!(notice("mail", Normal).lock_words(), "New message.");
        assert_eq!(notice("mail-waiting", High).lock_words(), "New message.");
        assert_eq!(notice("reminders", High).lock_words(), "Reminder.");
        assert_eq!(notice("health", High).lock_words(), LOCK_WORDS);
    }

    #[test]
    fn a_notice_is_trimmed_and_clipped_and_its_recommendation_checked() {
        let long = "x".repeat(MAX_TEXT_CHARS + 50);
        let n = Notice::new("helpers", "  Paseo  ", long, Normal, now());
        assert_eq!(n.title, "Paseo");
        assert_eq!(n.text.chars().count(), MAX_TEXT_CHARS);
        assert!(n.text.ends_with('\u{2026}'));
        assert!(n.is_open());
        let n = n.with_answers(vec![NoticeAnswer::new("Yes", "yes")], Some(3));
        assert_eq!(n.recommended, None);
        assert!(n.recommended_answer().is_none());
        let n = n.with_answers(vec![NoticeAnswer::new("Yes", "yes")], Some(0));
        assert_eq!(n.recommended_answer().map(|a| a.value.as_str()), Some("yes"));
    }

    #[test]
    fn an_answer_is_found_by_its_label_or_value_however_it_is_written() {
        let n = notice("helpers", High).with_answers(
            vec![NoticeAnswer::new("Don't merge", "deny"), NoticeAnswer::new("Merge it", "allow")],
            Some(1),
        );
        let value = |said: &str| n.answer_named(said).map(|a| a.value.clone());
        assert_eq!(value("dont merge").as_deref(), Some("deny"));
        assert_eq!(value("Don\u{2019}t merge.").as_deref(), Some("deny"));
        assert_eq!(value("ALLOW").as_deref(), Some("allow"));
        assert_eq!(value("merge it!").as_deref(), Some("allow"));
        assert_eq!(value("merge"), None, "a whole answer, not a part of one");
        assert_eq!(value("  "), None);
        assert_eq!(value("?!"), None);
    }

    #[test]
    fn what_needs_an_answer() {
        assert!(asking("helpers", Low).needs_answer());
        assert!(notice("helpers", High).needs_answer());
        assert!(notice("helpers", Critical).needs_answer());
        assert!(!notice("helpers", Normal).needs_answer());
        let mut answered = asking("helpers", High);
        answered.state = NoticeState::Answered;
        assert!(!answered.needs_answer());
        // A plain notification today's path showed is never "needs you"...
        let mut reminder = notice("calendar", High);
        reminder.legacy = true;
        assert!(!reminder.needs_answer());
        // ...but a question a turn waits on is, and so is one with answers.
        let mut question =
            notice("questions", High).with_reply(Reply::Question { id: "call-1".into() });
        question.legacy = true;
        assert!(question.needs_answer());
        let mut legacy_ask = asking("questions", Normal);
        legacy_ask.legacy = true;
        assert!(legacy_ask.needs_answer());
    }

    #[test]
    fn a_thread_line_or_a_held_brief_is_not_reaching_the_person() {
        let mut n = notice("jobs", Normal);
        n.delivered(Thread, true, "", now());
        n.delivered(Channel::Brief, true, "held", now());
        n.delivered(Push, false, "no phone", now());
        assert!(!n.reached());
        n.delivered(Desktop, true, "", now() + mins(1));
        assert!(n.reached());
        assert_eq!(n.updated_at, now() + mins(1));
        assert_eq!(n.deliveries.len(), 4);
    }

    #[test]
    fn a_notice_is_stored_as_tagged_data_and_leaves_out_what_is_empty() {
        let reply = Reply::Helper {
            connection: "paseo".into(),
            helper: "a1".into(),
            ask: HelperAsk::Permission,
            request: Some("r1".into()),
        };
        let json = serde_json::to_value(&reply).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"type": "helper", "connection": "paseo", "helper": "a1", "ask": "permission", "request": "r1"})
        );
        assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), reply);
        let n = notice("jobs", Normal);
        let json = serde_json::to_value(&n).unwrap();
        for absent in ["reply", "legacy", "answers", "held", "seen", "about"] {
            assert!(json.get(absent).is_none(), "{absent}");
        }
        assert_eq!(serde_json::from_value::<Notice>(json).unwrap(), n);
    }

    // ── The log ──

    #[test]
    fn a_newer_notice_replaces_an_open_one_with_its_key_and_keeps_its_history() {
        let mut log = NoticeLog::default();
        let mut older = notice("sync", Low).with_key("account:1:mail");
        older.held = true;
        older.delivered(Desktop, true, "", now());
        let older_id = older.id;
        log.push(older);
        let unrelated = notice("sync", Low).with_key("account:2:mail");
        let unrelated_id = unrelated.id;
        log.push(unrelated);
        let newer = Notice::new("sync", "Mail", "Syncing again", Low, now() + mins(5))
            .with_key("account:1:mail");
        let newer_id = newer.id;
        log.push(newer);
        assert_eq!(log.notices.len(), 3);
        let older = log.get(older_id).unwrap();
        assert_eq!(older.state, NoticeState::Resolved);
        assert!(!older.held, "no longer waiting for a batch");
        assert_eq!(older.updated_at, now() + mins(5));
        assert_eq!(older.deliveries.len(), 1, "its history is kept");
        assert!(log.get(unrelated_id).unwrap().is_open());
        assert_eq!(log.open_with_key("account:1:mail").map(|n| n.id), Some(newer_id));
        assert_eq!(log.open_with_key_mut("account:1:mail").map(|n| n.id), Some(newer_id));
    }

    #[test]
    fn a_settled_notice_is_left_alone_by_a_newer_one_with_its_key() {
        let mut log = NoticeLog::default();
        let mut answered = asking("helpers", High).with_key("helpers:p:a:r");
        answered.state = NoticeState::Answered;
        let id = answered.id;
        let updated = answered.updated_at;
        log.push(answered);
        log.push(
            Notice::new("helpers", "P", "Again", High, now() + mins(1)).with_key("helpers:p:a:r"),
        );
        assert_eq!(log.get(id).unwrap().state, NoticeState::Answered);
        assert_eq!(log.get(id).unwrap().updated_at, updated);
    }

    #[test]
    fn the_same_notice_pushed_twice_is_kept_once_as_it_is_now() {
        let mut log = NoticeLog::default();
        let mut n = notice("jobs", Normal).with_key("update:1");
        log.push(n.clone());
        log.push(notice("jobs", Normal));
        n.seen = true;
        log.push(n.clone());
        assert_eq!(log.notices.len(), 2);
        assert!(log.get(n.id).unwrap().seen);
        assert!(log.get(n.id).unwrap().is_open(), "never resolved by itself");
        assert_eq!(log.notices[0].id, n.id, "it keeps its place");
    }

    #[test]
    fn the_log_keeps_the_newest_and_never_drops_a_waiting_question_for_news() {
        let mut log = NoticeLog::default();
        let question = asking("helpers", High);
        let question_id = question.id;
        log.push(question);
        let mut first_news = None;
        for i in 0..MAX_NOTICES_KEPT + 10 {
            let made = now() + SignedDuration::from_secs(i as i64);
            let mut n = Notice::new("mail", "Sam", format!("Mail {i}"), Normal, made);
            n.legacy = true;
            first_news.get_or_insert(n.id);
            log.push(n);
        }
        assert_eq!(log.notices.len(), MAX_NOTICES_KEPT);
        assert!(log.get(question_id).is_some(), "the waiting question stays");
        assert!(log.get(first_news.unwrap()).is_none(), "the oldest news goes");
        assert_eq!(log.notices.last().unwrap().text, format!("Mail {}", MAX_NOTICES_KEPT + 9));
    }

    #[test]
    fn a_log_of_nothing_but_questions_drops_its_oldest() {
        let mut log = NoticeLog::default();
        let first = asking("helpers", High);
        let first_id = first.id;
        log.push(first);
        for _ in 0..MAX_NOTICES_KEPT {
            log.push(asking("helpers", High));
        }
        assert_eq!(log.notices.len(), MAX_NOTICES_KEPT);
        assert!(log.get(first_id).is_none());
    }

    #[test]
    fn what_needs_an_answer_is_listed_most_urgent_then_newest() {
        let mut log = NoticeLog::default();
        let old_high = Notice::new("helpers", "a", "old high", High, now());
        let new_high = Notice::new("helpers", "b", "new high", High, now() + mins(1));
        let critical = Notice::new("health", "c", "critical", Critical, now() - mins(5));
        let news = Notice::new("jobs", "d", "news", Normal, now());
        let want = vec![critical.id, new_high.id, old_high.id];
        for n in [old_high, new_high, critical, news] {
            log.push(n);
        }
        let ids: Vec<NoticeId> = log.needing_answer().iter().map(|n| n.id).collect();
        assert_eq!(ids, want);
    }

    #[test]
    fn notices_past_their_deadline_or_expiry_expire_once() {
        let mut log = NoticeLog::default();
        let mut past_deadline = asking("helpers", High).with_deadline(Some(now() - mins(1)));
        past_deadline.held = true;
        let mut past_expiry = notice("jobs", Normal);
        past_expiry.expires_at = Some(now());
        let future = notice("jobs", Normal).with_deadline(Some(now() + mins(1)));
        let mut answered = asking("helpers", High).with_deadline(Some(now() - mins(1)));
        answered.state = NoticeState::Answered;
        let ids = [past_deadline.id, past_expiry.id, future.id, answered.id];
        for n in [past_deadline, past_expiry, future, answered] {
            log.push(n);
        }
        assert_eq!(log.expire(now()), 2);
        let states: Vec<NoticeState> = ids.iter().map(|id| log.get(*id).unwrap().state).collect();
        assert_eq!(
            states,
            vec![
                NoticeState::Expired,
                NoticeState::Expired,
                NoticeState::Open,
                NoticeState::Answered
            ]
        );
        assert!(!log.get(ids[0]).unwrap().held, "an expired notice is not sent in a batch");
        assert_eq!(log.get(ids[0]).unwrap().updated_at, now());
        assert_eq!(log.expire(now()), 0);
    }

    // ── The person's half ──

    #[test]
    fn standing_requests_are_kept_newest_first_and_ended_ones_go_first() {
        let mut s = NoticeSettings::default();
        let mut ended = request("mail", "", None, now() - mins(100));
        ended.end("you asked me to stop", now() - mins(50));
        let ended_id = ended.id.clone();
        s.add(ended);
        let mut oldest_active = None;
        for i in 0..MAX_STANDING {
            let r = request("helpers", "", None, now() + SignedDuration::from_secs(i as i64));
            oldest_active.get_or_insert(r.id.clone());
            s.add(r);
        }
        assert_eq!(s.standing.len(), MAX_STANDING);
        assert!(s.standing.iter().all(|r| r.id != ended_id), "the ended one went first");
        let active = s.active();
        assert_eq!(active.len(), MAX_STANDING);
        assert!(active.windows(2).all(|w| w[0].created_at >= w[1].created_at));
        s.add(request("helpers", "", None, now() + mins(999)));
        assert_eq!(s.standing.len(), MAX_STANDING);
        assert!(
            s.standing.iter().all(|r| Some(&r.id) != oldest_active.as_ref()),
            "then the oldest"
        );
    }

    #[test]
    fn ending_a_request_twice_keeps_the_first_reason() {
        let mut r = request("helpers", "", Some(Voice), now());
        assert!(r.is_active());
        r.end("voice mode ended", now() + mins(1));
        r.end("you asked me to stop", now() + mins(2));
        assert!(!r.is_active());
        assert_eq!(r.ended_why, "voice mode ended");
        assert_eq!(r.ended_at, Some(now() + mins(1)));
    }

    #[test]
    fn away_holds_until_its_time_or_until_ended() {
        let mut s = NoticeSettings::default();
        assert!(!s.is_away(now()));
        s.away = Some(Away { said: "out for a hike".into(), since: now(), until: None });
        assert!(s.is_away(now() + mins(600)));
        s.away =
            Some(Away { said: "back at 4".into(), since: now(), until: Some(now() + mins(60)) });
        assert!(s.is_away(now() + mins(59)));
        assert!(!s.is_away(now() + mins(60)));
    }

    #[test]
    fn a_request_is_said_back_in_words() {
        let r = StandingRequest::new("helpers", "", Some(Voice), None, Until::VoiceEnds, "", now());
        assert_eq!(r.in_words(), "Coding tools and helpers, by voice, until you end voice mode");
        let r = StandingRequest::new(
            "helpers",
            "brave chipmunk",
            Some(Push),
            None,
            Until::EndOfDay,
            "",
            now(),
        );
        assert_eq!(
            r.in_words(),
            "Coding tools and helpers (brave chipmunk), on your phone, until the end of your day"
        );
        let r = StandingRequest::new("*", "", None, None, Until::Stop, "", now());
        assert_eq!(r.in_words(), "everything, wherever you are, until you stop it");
        assert_eq!(Until::BackAtDesk.in_words(), "until you're back at your desk");
    }

    #[test]
    fn a_requests_time_is_said_on_the_persons_clock_never_as_a_timestamp() {
        let zone = jiff::tz::TimeZone::get("Asia/Kolkata").unwrap();
        // now() is 20:30 in Kolkata on Thursday, December 3.
        let said = |local: &str| Until::At { at: kolkata(local) }.in_words_for(&zone, now());
        assert_eq!(said("2026-12-03T22:00"), "until 22:00");
        assert_eq!(said("2026-12-04T09:00"), "until tomorrow 09:00");
        assert_eq!(said("2026-12-05T09:00"), "until Sat, Dec 5, 09:00");
        assert_eq!(said("2027-01-04T09:00"), "until Mon, Jan 4, 2027, 09:00");
        let r = StandingRequest::new(
            "helpers",
            "",
            Some(Voice),
            None,
            Until::At { at: kolkata("2026-12-03T22:00") },
            "",
            now(),
        );
        assert_eq!(r.in_words_for(&zone, now()), "Coding tools and helpers, by voice, until 22:00");
        // What has no time reads the same either way.
        assert_eq!(Until::VoiceEnds.in_words_for(&zone, now()), Until::VoiceEnds.in_words());
        // With no zone at hand, UTC in words -- not the stored timestamp.
        let r = StandingRequest::new(
            "helpers",
            "",
            Some(Voice),
            None,
            Until::At { at: at("2026-12-03T23:00:00Z") },
            "",
            now(),
        );
        assert_eq!(r.in_words(), "Coding tools and helpers, by voice, until Thu, Dec 3, 23:00 UTC");
        assert!(!r.in_words().contains("2026-12-03T"), "{}", r.in_words());
    }

    #[test]
    fn a_request_saved_before_its_end_was_kept_still_reads() {
        let r = StandingRequest::new("helpers", "", None, None, Until::EndOfDay, "", now());
        assert_eq!(r.ends_at, None);
        let json = serde_json::to_value(&r).unwrap();
        assert!(json.get("endsAt").is_none(), "not written while unset");
        assert_eq!(serde_json::from_value::<StandingRequest>(json).unwrap(), r);
        let mut r = r;
        r.ends_at = Some(now() + mins(420));
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["endsAt"], serde_json::json!("2026-12-03T22:00:00Z"));
        assert_eq!(serde_json::from_value::<StandingRequest>(json).unwrap(), r);
    }

    #[test]
    fn settings_saved_without_a_limit_get_the_default() {
        let s: NoticeSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, NoticeSettings::default());
        assert_eq!(s.limit_per_hour, DEFAULT_LIMIT_PER_HOUR);
        assert_eq!(s.email_from, None, "no mail account chosen: notices are never emailed");
        let json = serde_json::to_value(&s).unwrap();
        assert!(json.get("emailFrom").is_none(), "not written while unset");
        let chosen = NoticeSettings {
            email_from: Some(crate::id::AccountId::new()),
            ..NoticeSettings::default()
        };
        let json = serde_json::to_value(&chosen).unwrap();
        assert_eq!(
            serde_json::from_value::<NoticeSettings>(json).unwrap().email_from,
            chosen.email_from
        );
    }

    // ── The person's day ──

    pub(super) fn in_kolkata(quiet: Option<(&str, &str)>) -> AgentSettings {
        let mut s =
            AgentSettings { timezone: Some("Asia/Kolkata".into()), ..AgentSettings::default() };
        if let Some((start, end)) = quiet {
            s.quiet_hours = QuietHours { enabled: true, start: start.into(), end: end.into() };
        }
        s
    }

    /// `local`, a wall-clock time in Kolkata (no daylight saving), as a
    /// timestamp.
    pub(super) fn kolkata(local: &str) -> Timestamp {
        let zone = jiff::tz::TimeZone::get("Asia/Kolkata").unwrap();
        local.parse::<jiff::civil::DateTime>().unwrap().to_zoned(zone).unwrap().timestamp()
    }
}
