//! Which part of the vault a tool, a record or a number belongs to.
//!
//! Here rather than with the tools because records answer to it too: a
//! deleted thing, a file's reference and a measure each name the domain that
//! may see them, and the record model must not depend on the assistant.
//!
//! Whether a vault can serve a domain is asked of the vault, by the tools: a
//! trait of theirs gives `Domain` its `available`.

use crate::record::RecordKind;

/// Which optional storage domain a tool needs.
///
/// Checked before the model is ever told a tool exists, so a vault on the
/// Markdown backend offers an assistant that can read and write entries and
/// is not offered — and cannot hallucinate having — a task list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Journals,
    Notes,
    Tasks,
    Calendars,
    Library,
    Trackers,
    Purpose,
    /// The assistant's own standing work.
    Routines,
    /// Work it takes on in the background -- see `jatayu_assistant::tools::jobs`.
    Jobs,
    Agent,
    /// Mailboxes, threads, drafts and the outbox -- see `jatayu_assistant::tools::mail`.
    ///
    /// Availability here only asks what every other domain asks: does the
    /// backend store this at all. *Which* mail tools a given caller actually
    /// sees is a second, caller-shaped question -- whether any account
    /// permits them -- that `jatayu_assistant::tools::available` does not ask and `jatayu_assistant::tools::available_for`
    /// does; see that function and `jatayu_assistant::tools::mail::offered_to`.
    Mail,
    /// Meeting notes: the recording history and the transcripts kept beside
    /// them -- see `jatayu_assistant::tools::meetings`. Read-only: nothing here starts
    /// a recording or names a speaker, both of which need the pipeline
    /// `jatayu_service::meeting` owns.
    Meetings,
    /// The Feed: what somebody follows, and the stories it brings -- see
    /// `jatayu_assistant::tools::news`.
    News,
    /// Money: accounts, transactions, categories, budgets, subscriptions and
    /// stocks -- see `jatayu_assistant::tools::money` and `jatayu_assistant::tools::stocks`. Never a credential: no tool here reads the
    /// Plaid keys or a link's token, and none could.
    Money,
    /// Screen time: how long went on which apps and sites -- see
    /// `jatayu_assistant::tools::screentime`. Read-only, and never a window title.
    ScreenTime,
    /// Files: finding, reading and organising what is in the files folder
    /// and the sealed files -- see `jatayu_assistant::tools::files`. Gated by
    /// [`crate::files::FilesSettings::assistant_access`].
    Files,
    /// Health: what a watch measured, medications and doses, conditions,
    /// labs, documents and meals -- see `jatayu_assistant::tools::health`. Never a
    /// dose change or a diagnosis.
    Health,
    /// Practice: what somebody is getting better at, and the cards and cases
    /// for it -- see `jatayu_assistant::tools::practice`.
    Practice,
}

/// The domains private enough that an MCP client reaches them only through a
/// token that names each one, a background job never reaches them at all, and
/// a tool of another domain that could hand one of their records over leaves
/// it out for a caller that may not see it (`jatayu_assistant::tools::ToolContext::withheld`).
///
///
/// One list, read by `jatayu-server`'s `mcp.rs`, `jatayu-service`'s
/// `domains::meta` and its agent's job tools, so that a fifth such domain is
/// added once and kept from every one of them alike.
pub const PRIVATE_DOMAINS: &[Domain] =
    &[Domain::Money, Domain::ScreenTime, Domain::Files, Domain::Health];

impl Domain {
    /// What a person calls this domain, for a sentence that says it was kept
    /// from them.
    pub fn label(self) -> &'static str {
        match self {
            Domain::Journals => "Journals",
            Domain::Notes => "Notes",
            Domain::Tasks => "Tasks",
            Domain::Calendars => "Calendars",
            Domain::Library => "Library",
            Domain::Trackers => "Trackers",
            Domain::Purpose => "Purpose",
            Domain::Routines => "Routines",
            Domain::Jobs => "Jobs",
            Domain::Agent => "Assistant",
            Domain::Mail => "Mail",
            Domain::Meetings => "Meetings",
            Domain::News => "Feed",
            Domain::Money => "Money",
            Domain::ScreenTime => "Screen time",
            Domain::Files => "Files",
            Domain::Health => "Health",
            Domain::Practice => "Practice",
        }
    }

    /// Every domain there is, in no particular order. Exists so a test that
    /// means "every domain" can say so, rather than enumerating them by hand
    /// and silently going stale the day one is added.
    pub const ALL: [Domain; 18] = [
        Domain::Journals,
        Domain::Notes,
        Domain::Tasks,
        Domain::Calendars,
        Domain::Library,
        Domain::Trackers,
        Domain::Purpose,
        Domain::Routines,
        Domain::Jobs,
        Domain::Agent,
        Domain::Mail,
        Domain::Meetings,
        Domain::News,
        Domain::Money,
        Domain::ScreenTime,
        Domain::Files,
        Domain::Health,
        Domain::Practice,
    ];

    /// The app whose switch takes this domain's tools away from the assistant
    /// -- an interface section id, as [`SetupProgress::apps_off`] keeps them --
    /// or `None` for a domain whose tools stay whatever is switched off.
    ///
    /// A person who switches an app off has said they do not use it, so the
    /// assistant is not told its tools exist either: it would otherwise offer
    /// to file a task in an app they never see, or answer from a mailbox they
    /// put away. What stays is what the assistant itself stands on: the
    /// journal, which cannot be switched off; the library, whose people,
    /// books, recipes and places it draws on whatever it is asked; habits,
    /// areas and goals, which the journal and Home show as well; and its own
    /// routines, jobs, memories and proposals.
    ///
    /// [`SetupProgress::apps_off`]: crate::setup::SetupProgress::apps_off
    pub fn app(self) -> Option<&'static str> {
        match self {
            Domain::Notes | Domain::Meetings => Some("notes"),
            Domain::Tasks => Some("todo"),
            Domain::Calendars => Some("calendar"),
            Domain::Mail => Some("mail"),
            Domain::News => Some("feed"),
            Domain::Money => Some("money"),
            Domain::ScreenTime => Some("screentime"),
            Domain::Files => Some("files"),
            Domain::Health => Some("health"),
            Domain::Practice => Some("practice"),
            Domain::Journals
            | Domain::Library
            | Domain::Trackers
            | Domain::Purpose
            | Domain::Routines
            | Domain::Jobs
            | Domain::Agent => None,
        }
    }

    /// Written out rather than defaulted, so adding a domain is a decision
    /// somebody made rather than one they inherited. A `Passwords` variant
    /// added here without a line in this match will not compile.
    pub fn sensitivity(self) -> Sensitivity {
        match self {
            Domain::Journals
            // A note is writing, like an entry, and is the place the
            // assistant puts anything longer than a paragraph of its own.
            | Domain::Notes
            | Domain::Tasks
            | Domain::Calendars
            | Domain::Library
            | Domain::Trackers
            // Areas and goals are the shape of somebody's life rather than
            // its contents, and the assistant is specifically for reasoning
            // about them -- "what did I actually spend the week on" is the
            // question the Overview exists to answer.
            | Domain::Purpose
            // Its own work. A routine that made a routine is the one
            // recursion worth thinking about, and the answer is in
            // `run_create_routine`: an unattended run may not.
            | Domain::Routines
            // Its background work: a question it is still looking into, and
            // what it found. Nothing here that a turn could not read anyway.
            | Domain::Jobs
            | Domain::Agent
            // Mail is written by strangers and its tools reach strangers,
            // which is a real risk -- but it is not the risk `Secret`
            // exists for. `Secret` is about *disclosure*: a tool that
            // should never be offered at all, whatever the settings say.
            // Mail's risk is handled instead, and handled per call: the
            // per-account switch in `AgentMailAccess`, the assistant's own
            // acknowledgement gate, `Effect::Outward`'s unconditional
            // confirmation, and the refusal on an unattended run. Excluding
            // the whole domain would also remove the thing that makes those
            // gates worth having -- an assistant that can triage and draft.
            | Domain::Mail
            // A transcript is every word somebody said on a call, which
            // sounds like the argument for `Secret` -- but the assistant is
            // specifically for reasoning about what was discussed, the same
            // case `Purpose` already makes for the shape of somebody's life.
            // What a voiceprint actually protects -- that biometric data
            // never leaves the machine, and is never handed to a model at
            // all -- is a guarantee this catalogue does not carry in the
            // first place: no tool here returns one, or a `voiceprint_id`,
            // or anything an embedding could be reconstructed from.
            | Domain::Meetings
            // Stories are strangers' words, like mail, and are handed to the
            // model under `untrusted_text` for the same reason; but nothing
            // here discloses anything about the person beyond what they
            // follow, and summarising what arrived is the point.
            | Domain::News
            // What somebody earns and spends is as private as anything here,
            // but it is not the risk `Secret` exists for: the assistant is
            // specifically for "what did I spend on food" and "can I afford
            // this", and no tool returns a credential or an account number
            // (masks only). Its risk is handled the mail way: every money
            // read taints the turn, so a fetch after one asks first, and a
            // transaction's description -- often the sender's own words --
            // reaches the model as untrusted text. See `jatayu_assistant::tools::money`
            // and the service's `ConfirmGate`.
            | Domain::Money
            // Which apps and sites, for how long: private, but the person's
            // own and the point of asking. No tool returns a window title --
            // the one part a stranger writes (a page's or a message's) -- so
            // nothing here is untrusted text.
            | Domain::ScreenTime
            // The person's own files, but not only words they wrote: a file
            // can have come from anywhere -- a sync tool, a download, a
            // chat. Handled the mail way: reading a file's contents taints
            // the turn, and what was read reaches the model as untrusted
            // text. Finding files by name and date does not.
            | Domain::Files => Sensitivity::Ordinary,
            // Somebody's body, medicines and diagnoses: as private as
            // anything here, but the person asked for an assistant that
            // reads it ("does rice spike me", "when is my TSH due"), and
            // chose cloud models for it. Handled the money way: a health read
            // taints the turn, and what a stranger wrote -- a document's text,
            // a food database's names, a source's device names -- reaches the
            // model as untrusted text. No tool changes a dose or a plan
            // without the person. See `jatayu_assistant::tools::health`.
            | Domain::Health => Sensitivity::Ordinary,
            // What somebody is learning and keeps getting wrong: private, but
            // the person's own and the point of asking. A card may have been
            // kept from a stranger's words, so what a tool reads back is
            // marked with where it came from. See `jatayu_assistant::tools::practice`.
            Domain::Practice => Sensitivity::Ordinary,
        }
    }
}

/// The domain a record kind's tools live in, for the thirty kinds one
/// actually does -- a `RecordKind::Proposal` names work the assistant
/// prepared, not a domain of its own, and answers `None`. Coarser than
/// [`RecordKind`] on purpose, the same way [`Domain::sensitivity`] and
/// `jatayu_assistant::tools::available` already are: several kinds share one domain (`Project`,
/// `Task` and `Block` are all `Domain::Tasks`), because a tool list is
/// offered per domain, not per table.
impl TryFrom<RecordKind> for Domain {
    type Error = ();

    fn try_from(kind: RecordKind) -> Result<Domain, ()> {
        match kind {
            RecordKind::Journal | RecordKind::Entry => Ok(Domain::Journals),
            // Templates are stored beside notes, and the notes tools are
            // where the assistant reads them.
            RecordKind::Note | RecordKind::Template => Ok(Domain::Notes),
            RecordKind::Project | RecordKind::Task | RecordKind::Block => Ok(Domain::Tasks),
            RecordKind::Calendar | RecordKind::Event => Ok(Domain::Calendars),
            RecordKind::Kind | RecordKind::Item | RecordKind::Log => Ok(Domain::Library),
            RecordKind::Tracker | RecordKind::Reading => Ok(Domain::Trackers),
            RecordKind::Area | RecordKind::Goal => Ok(Domain::Purpose),
            RecordKind::Routine | RecordKind::RoutineRun => Ok(Domain::Routines),
            RecordKind::Job => Ok(Domain::Jobs),
            RecordKind::Conversation
            | RecordKind::Message
            | RecordKind::Memory
            | RecordKind::Skill
            | RecordKind::MemoryTopic
            | RecordKind::Change => Ok(Domain::Agent),
            // Accounts have no tool domain of their own -- `Domain::Mail`
            // requires both `supports_mail()` and `supports_accounts()` --
            // so an account's tools are the mail domain's.
            RecordKind::Account
            | RecordKind::Mailbox
            | RecordKind::MailMessage
            | RecordKind::Thread
            | RecordKind::Draft
            | RecordKind::Op => Ok(Domain::Mail),
            // Only meetings write observations so far.
            RecordKind::Recording
            | RecordKind::Transcript
            | RecordKind::Voiceprint
            | RecordKind::Observation => Ok(Domain::Meetings),
            RecordKind::NewsSource | RecordKind::Story => Ok(Domain::News),
            RecordKind::BankLink
            | RecordKind::BankAccount
            | RecordKind::Txn
            | RecordKind::MoneyCategory
            | RecordKind::MoneyRule => Ok(Domain::Money),
            RecordKind::ScreenApp | RecordKind::ScreenCategory => Ok(Domain::ScreenTime),
            RecordKind::File | RecordKind::Album => Ok(Domain::Files),
            RecordKind::HealthSource
            | RecordKind::Workout
            | RecordKind::Medication
            | RecordKind::Dose
            | RecordKind::Condition
            | RecordKind::LabResult
            | RecordKind::HealthDocument
            | RecordKind::Allergy
            | RecordKind::Food
            | RecordKind::Meal
            | RecordKind::BodyCheckin
            | RecordKind::HealthEntry => Ok(Domain::Health),
            RecordKind::PracticeTopic | RecordKind::PracticeItem => Ok(Domain::Practice),
            // The pages' tools are the assistant's own domain's, and a card of
            // somebody's own is placed on those pages.
            RecordKind::CustomCard => Ok(Domain::Agent),
            RecordKind::Sitting | RecordKind::SavedSession => Ok(Domain::Tasks),
            // Proposed work, not a domain a tool list is offered for.
            RecordKind::Proposal => Err(()),
            // No tools read writing help yet. The feedback pass that will is
            // why it is kept -- see `crate::writing`.
            RecordKind::WritingAssist => Err(()),
            // No tools read what was learned: it is in the prompts, and on
            // its own page.
            RecordKind::LearningCase => Err(()),
            // About every domain at once: `list_activity` asks for the whole
            // assistant's scope of its own accord.
            RecordKind::Activity => Err(()),
        }
    }
}

/// Whether a domain's tools may be put in front of a model at all.
///
/// Not a setting, and not a confirmation. The distinction it draws is between
/// data that is *private* -- which is all of it, and which the assistant is
/// specifically for -- and data whose disclosure is the whole of its harm.
///
/// The reason this exists before the domain that needs it: prompt injection
/// already has a path in. A fetched web page, an imported calendar, an entry
/// somebody else wrote -- all of them reach the model's context, and a model
/// that can be talked into calling a tool can be talked into calling that one.
/// For a task list the worst case is a wrongly-created task. For a stored
/// password it is exfiltration, and no amount of confirming makes that a risk
/// worth carrying for the convenience of asking an assistant about it.
///
/// So a `Secret` domain is absent from `jatayu_assistant::tools::available`, which is what both the
/// model and the palette read. There is no flag to turn it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensitivity {
    /// Private, like everything here, and reachable by the assistant.
    Ordinary,
    /// Never offered to a model, whatever the settings say.
    Secret,
}
