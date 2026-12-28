//! What kind of record this is, named once.
//!
//! Every persisted record already had a spelling for its kind scattered
//! across several surfaces that must never drift from each other: the label
//! its ciphertext is bound under (`*_aad`), the column value a purpose
//! pointer files it under (`store-sql`'s `purposes.record_kind`), the table
//! `record_secrets.owner_kind` names it by, and the noun an "X not found"
//! error uses. [`RecordKind`] is the one enum that names a record kind;
//! [`aad_word`](RecordKind::aad_word), [`purpose_column`](RecordKind::purpose_column),
//! [`secret_owner`](RecordKind::secret_owner) and
//! [`not_found_noun`](RecordKind::not_found_noun) are what each surface
//! reads a literal spelling from.
//!
//! Every spelling below is a literal typed into the kind's row of one table,
//! never a derivation from a variant's own name (`Debug`, `stringify!`, and so
//! on). A rename of a variant must not silently rename a byte on disk; the
//! literal has to be typed out again for that to happen, and typing it out
//! again is what the tests in `crates/jatayu-core/tests/pinned_strings.rs`
//! and this module's own tests are there to catch.
//!
//! [`RecordDescriptor`] is the other half: the *identity* of one record
//! type — its kind, its id type, and the `aad` label a specific id seals
//! under. `aad` always forwards to the `*_aad` function that already
//! existed for that record, so moving a record's identity in here changes
//! nothing about what gets written.

pub(crate) mod aad;

use std::fmt::Display;
use std::str::FromStr;

use crate::id::{
    AccountId, AreaId, BlockId, CalendarId, ConversationId, DraftId, EntryId, EventId, GoalId,
    ItemId, JobId, JournalId, KindId, LogId, MailMessageId, MailboxId, MemoryId, MessageId,
    NewsSourceId, NoteId, OpId, ProjectId, ProposalId, ReadingId, RecordingId, RoutineId,
    RoutineRunId, SkillId, StoryId, TaskId, TemplateId, ThreadId, TrackerId, TranscriptId,
    VoiceprintId, WritingId,
};

/// Whether an export carries a kind of record -- see `jatayu-transfer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    /// The id of the part that writes it.
    Part(&'static str),
    /// No part writes it, and why. "not exported yet" marks a gap rather
    /// than a decision.
    LeftOut(&'static str),
}

/// Writes [`RecordKind`], [`RecordKind::ALL`] and each of its accessors from
/// one table, a row a kind. Every column is required, so a new kind has to
/// answer each question before this builds.
macro_rules! record_kinds {
    ($(
        $(#[$meta:meta])*
        $kind:ident => $aad:literal, $noun:literal, $purpose:expr, $secret:expr, $export:expr;
    )*) => {
        /// The kind of one persisted record — every table `jatayu-store-sql`
        /// gives the generic `Record` treatment to (see that crate's
        /// `record.rs`), named once so the surfaces that each spell it differently
        /// have one enum to spell it from.
        ///
        /// Deliberately not `Copy`-derived-into-a-string: see the module docs for
        /// why every spelling is typed out in its row.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum RecordKind {
            $($(#[$meta])* $kind,)*
        }

        impl RecordKind {
            /// Every kind, for a test that means "every kind".
            pub const ALL: &'static [RecordKind] = &[$(RecordKind::$kind),*];

            /// The word inside `jatayu.<word>.v1:<id>` — the label a record's
            /// ciphertext is bound to. Pinned, for a fixed id, in
            /// `crates/jatayu-core/tests/pinned_strings.rs`; this is the second
            /// place that spelling has to be typed out, in
            /// `crates/jatayu-core/src/record.rs`'s own tests, so the two cannot
            /// drift without a test noticing.
            pub fn aad_word(self) -> &'static str {
                match self {
                    $(RecordKind::$kind => $aad,)*
                }
            }

            /// The literal `jatayu-store-sql` `purposes.record_kind` value this
            /// kind's rows are filed under, for the eight kinds a purpose pointer
            /// can actually attach to (`store-sql`'s own `purpose::RecordKind`
            /// before this phase). `None` for every other kind, including
            /// `Calendar`'s own `Record` impl not carrying one directly — see
            /// `crates/jatayu-store-sql/src/calendars.rs`'s docs on why a
            /// calendar's purpose is computed rather than stored on the record.
            pub fn purpose_column(self) -> Option<&'static str> {
                match self {
                    $(RecordKind::$kind => $purpose,)*
                }
            }

            /// The literal `record_secrets.owner_kind` this kind's per-record
            /// secrets are filed under, where one exists: accounts (see
            /// `jatayu_core::account::ACCOUNT_SECRET_OWNER_KIND`) and bank links.
            pub fn secret_owner(self) -> Option<&'static str> {
                match self {
                    $(RecordKind::$kind => $secret,)*
                }
            }

            /// The word an "X not found" [`crate::error::Error`] names this kind
            /// with — `jatayu-store-sql`'s old `Record::KIND` constant.
            ///
            /// Equal to [`aad_word`](RecordKind::aad_word) for every kind but five.
            /// The two Practice records and a custom card are said in words, "practice
            /// topic", "practice item" and "custom card". An area seals as `role`, the word it went by when its label was fixed,
            /// and is reported as the `"area"` the interface calls it. And a piece of
            /// mail seals as `mail_message` but has always been reported
            /// as a plain `"message"` not found, because `store-sql`'s `Record for
            /// Message` in `mail/mod.rs` gave it `const KIND: &'static str =
            /// "message"` while its `aad` pointed at `mail::message_aad`, which
            /// says `mail_message`. Kept apart here rather than merged, so that
            /// difference — which was already true before this phase — stays true
            /// rather than being quietly resolved one way or the other.
            pub fn not_found_noun(self) -> &'static str {
                match self {
                    $(RecordKind::$kind => $noun,)*
                }
            }

            /// Which part of an export carries this kind, or why none does.
            pub fn export(self) -> Export {
                match self {
                    $(RecordKind::$kind => $export,)*
                }
            }
        }
    };
}

// variant => aad word, not-found noun, purpose column, secret owner,
//     export part
record_kinds! {
    Journal => "journal", "journal", None, None,
        Export::Part("journal");
    Entry => "entry", "entry", Some("entry"), None,
        Export::Part("journal");
    Note => "note", "note", Some("note"), None,
        Export::Part("notes");
    /// A shape to start writing from -- see [`crate::template::Template`].
    Template => "template", "template", None, None,
        Export::Part("templates");
    Project => "project", "project", Some("project"), None,
        Export::Part("todo");
    Task => "task", "task", Some("task"), None,
        Export::Part("todo");
    Block => "block", "block", Some("block"), None,
        Export::Part("todo");
    Calendar => "calendar", "calendar", Some("calendar"), None,
        Export::Part("calendar");
    Event => "event", "event", None, None,
        Export::Part("calendar");
    /// A shelf: what the library domain calls `Kind` — see
    /// [`crate::library::Kind`]. Named after the type and table
    /// (`kinds`), not the plainer "shelf" the interface shows, because
    /// that is what every other surface already calls it.
    Kind => "kind", "kind", None, None,
        Export::Part("library");
    Item => "item", "item", Some("item"), None,
        Export::Part("library");
    Log => "log", "log", None, None,
        Export::Part("library");
    Tracker => "tracker", "tracker", Some("tracker"), None,
        Export::Part("trackers");
    Reading => "reading", "reading", None, None,
        Export::Part("trackers");
    /// A part of a life -- `Area` the type, `"role"` in its AEAD label, the
    /// word storage spells it with. See [`RecordKind::aad_word`].
    Area => "role", "area", None, None,
        Export::Part("purpose");
    Goal => "goal", "goal", None, None,
        Export::Part("purpose");
    Routine => "routine", "routine", None, None,
        Export::Part("assistant");
    /// One run of a routine — `RoutineRun` the type, `"run"` on the wire.
    /// See [`RecordKind::aad_word`].
    RoutineRun => "run", "run", None, None,
        Export::LeftOut("a run is housekeeping that cleans itself up; what it said is in its conversation");
    /// Background work -- see [`crate::job::Job`].
    Job => "job", "job", None, None,
        Export::LeftOut("background work: housekeeping that cleans itself up");
    Proposal => "proposal", "proposal", None, None,
        Export::LeftOut("a suggestion nobody has agreed to is not yet the person's data");
    Conversation => "conversation", "conversation", None, None,
        Export::Part("assistant");
    /// A message in one of the assistant's own conversations. Not to be
    /// confused with [`RecordKind::MailMessage`], a piece of mail.
    Message => "message", "message", None, None,
        Export::Part("assistant");
    Memory => "memory", "memory", None, None,
        Export::Part("assistant");
    /// A process the assistant was given for a certain kind of request. See
    /// [`crate::agent::Skill`].
    Skill => "skill", "skill", None, None,
        Export::Part("assistant");
    /// A topic in the tree the assistant's memories are filed under -- see
    /// [`crate::agent::topics::MemoryTopic`].
    MemoryTopic => "memory_topic", "memory_topic", None, None,
        Export::Part("assistant");
    /// Something the assistant changed on its own, kept to be undone -- see
    /// [`crate::agent::changes::Change`].
    Change => "change", "change", None, None,
        Export::LeftOut("an undo record; what was changed is exported as it stands");
    Account => "account", "account", None, Some("account"),
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    Mailbox => "mailbox", "mailbox", None, None,
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    /// A piece of mail. Its `aad_word` is `"mail_message"`; its
    /// `not_found_noun` stayed `"message"`, matching the literal
    /// `store-sql` already used — see that method's docs.
    MailMessage => "mail_message", "message", None, None,
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    Thread => "thread", "thread", None, None,
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    Draft => "draft", "draft", None, None,
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    Op => "op", "op", None, None,
        Export::LeftOut("mail and accounts are left out on purpose: the provider is their backup");
    Recording => "recording", "recording", None, None,
        Export::LeftOut("not exported yet: only the numbers worked out from it travel, as observations");
    Transcript => "transcript", "transcript", None, None,
        Export::LeftOut("not exported yet: only the numbers worked out from it travel, as observations");
    Voiceprint => "voiceprint", "voiceprint", None, None,
        Export::LeftOut("biometric data, which does not leave the machine");
    /// One event's numbers -- see [`crate::measure::Observation`]. Not a
    /// [`RecordDescriptor`]: its key is the record it was worked out from.
    Observation => "observation", "observation", None, None,
        Export::Part("observations");
    /// Something followed in the Feed -- see [`crate::news::NewsSource`].
    NewsSource => "news_source", "news_source", None, None,
        Export::Part("feed");
    /// A story a source brought -- see [`crate::news::Story`].
    Story => "story", "story", None, None,
        Export::Part("feed");
    /// One use of writing help -- see [`crate::writing::WritingAssist`].
    WritingAssist => "writing_assist", "writing_assist", None, None,
        Export::LeftOut("not exported yet");
    /// One sign-in at a bank -- see [`crate::money::BankLink`].
    // The secret is the link's access token -- see
    // `jatayu_core::money::BANK_LINK_SECRET_OWNER_KIND`.
    BankLink => "bank_link", "bank_link", None, Some("bank_link"),
        Export::LeftOut("a sign-in at a bank is a credential; the bank's name travels with its accounts");
    /// An account a link brought, or one kept by hand -- see
    /// [`crate::money::BankAccount`].
    BankAccount => "bank_account", "bank_account", None, None,
        Export::Part("money");
    /// A transaction -- see [`crate::money::Txn`].
    Txn => "txn", "txn", None, None,
        Export::Part("money");
    /// A spending or income category, with its budget -- see
    /// [`crate::money::MoneyCategory`].
    MoneyCategory => "money_category", "money_category", None, None,
        Export::Part("money");
    /// A rule that sorts transactions as they arrive -- see
    /// [`crate::money::MoneyRule`].
    MoneyRule => "money_rule", "money_rule", None, None,
        Export::Part("money");
    /// A person's label for an app or a site -- see
    /// [`crate::screentime::ScreenApp`].
    ScreenApp => "screen_app", "screen_app", None, None,
        Export::Part("screentime");
    /// A category screen time is filed under -- see
    /// [`crate::screentime::ScreenCategory`].
    ScreenCategory => "screen_category", "screen_category", None, None,
        Export::Part("screentime");
    /// One file in the files catalog -- see [`crate::files::FileEntry`].
    File => "file", "file", None, None,
        Export::LeftOut("not exported yet: the Files app has no part; a health record's files travel with it");
    /// An album of files -- see [`crate::files::Album`].
    Album => "album", "album", None, None,
        Export::LeftOut("not exported yet");
    /// A connection health data arrives through -- see [`crate::health::HealthSource`].
    HealthSource => "health_source", "health_source", None, None,
        Export::Part("health");
    /// A workout -- see [`crate::health::Workout`].
    Workout => "workout", "workout", None, None,
        Export::Part("health");
    /// A medication or supplement -- see [`crate::health::Medication`].
    Medication => "medication", "medication", None, None,
        Export::Part("health");
    /// One dose taken or skipped -- see [`crate::health::Dose`].
    Dose => "dose", "dose", None, None,
        Export::Part("health");
    /// A condition somebody lives with, and its care plan -- see [`crate::health::Condition`].
    Condition => "condition", "condition", None, None,
        Export::Part("health");
    /// One lab test result -- see [`crate::health::LabResult`].
    LabResult => "lab_result", "lab_result", None, None,
        Export::Part("health");
    /// A clinical document and its sealed files -- see [`crate::health::HealthDocument`].
    HealthDocument => "health_document", "health_document", None, None,
        Export::Part("health");
    /// An allergy -- see [`crate::health::Allergy`].
    Allergy => "allergy", "allergy", None, None,
        Export::Part("health");
    /// A food, with its nutrients -- see [`crate::health::Food`].
    Food => "food", "food", None, None,
        Export::Part("health");
    /// A meal eaten -- see [`crate::health::Meal`].
    Meal => "meal", "meal", None, None,
        Export::Part("health");
    /// A body check-in -- see [`crate::health::BodyCheckin`].
    BodyCheckin => "body_checkin", "body_checkin", None, None,
        Export::Part("health");
    /// A mood, check-in, pain or injury -- see [`crate::health::HealthEntry`].
    HealthEntry => "health_entry", "health_entry", None, None,
        Export::Part("health");
    /// Something to get better at -- see [`crate::practice::PracticeTopic`].
    PracticeTopic => "practice_topic", "practice topic", None, None,
        Export::Part("practice");
    /// One thing to practise -- see [`crate::practice::PracticeItem`].
    PracticeItem => "practice_item", "practice item", None, None,
        Export::Part("practice");
    /// A card of somebody's own HTML and CSS -- see
    /// [`crate::board::custom::CustomCard`].
    CustomCard => "custom_card", "custom card", None, None,
        Export::Part("cards");
    /// A session under way, or lately done -- see
    /// [`crate::sitting::Sitting`].
    Sitting => "sitting", "session", None, None,
        Export::LeftOut("the working state of a session; what came of it is in Health, the calendar and the journal");
    /// A session saved to be done again -- see
    /// [`crate::sitting::SavedSession`].
    SavedSession => "saved_session", "saved session", None, None,
        Export::Part("sessions");
    /// One thing a prompt learns from -- see
    /// [`crate::learning::LearningCase`]. What it learned is one record a
    /// prompt, keyed by the prompt, and so has no kind here.
    LearningCase => "learning_case", "thing learned from", None, None,
        Export::LeftOut("evidence a prompt learns from, kept for a year; a backup carries it and what was learned");
    /// One line of what happened -- see [`crate::activity::Activity`].
    Activity => "activity", "activity", None, None,
        Export::LeftOut("the record of what Jatayu did and when the app was used, about this copy of it; a backup carries it");
}

/// The identity of one record type: its kind, its id type, and how an id
/// becomes the associated data its ciphertext is bound to.
///
/// `aad` always forwards to the `*_aad` function that already existed for
/// this record — see the impls below — so that giving a record type this
/// trait cannot itself change a byte that gets sealed.
pub trait RecordDescriptor {
    const KIND: RecordKind;
    type Id: Display + FromStr + Copy;

    fn id(&self) -> Self::Id;
    fn aad(id: Self::Id) -> Vec<u8>;
}

/// Writes the [`RecordDescriptor`] impl for each record: the record type, its
/// kind, its id type, and the function that builds the id's AAD. Every record
/// reads its id from an `id` field, so that part is the same each time.
macro_rules! record_descriptors {
    ($($record:ty, $kind:ident, $id:ty, $aad:path;)*) => {$(
        impl RecordDescriptor for $record {
            const KIND: RecordKind = RecordKind::$kind;
            type Id = $id;
            fn id(&self) -> Self::Id {
                self.id
            }
            fn aad(id: Self::Id) -> Vec<u8> {
                $aad(id)
            }
        }
    )*};
}

record_descriptors! {
    crate::model::Journal, Journal, JournalId, aad::journal_aad;
    crate::model::Entry, Entry, EntryId, aad::entry_aad;
    crate::note::Note, Note, NoteId, aad::notes::note_aad;
    crate::template::Template, Template, TemplateId, aad::notes::template_aad;
    crate::task::Project, Project, ProjectId, aad::tasks::project_aad;
    crate::task::Task, Task, TaskId, aad::tasks::task_aad;
    crate::task::TimeBlock, Block, BlockId, aad::tasks::block_aad;
    crate::calendar::Calendar, Calendar, CalendarId, aad::calendars::calendar_aad;
    crate::calendar::Event, Event, EventId, aad::calendars::event_aad;
    crate::library::Kind, Kind, KindId, aad::library::kind_aad;
    crate::library::Item, Item, ItemId, aad::library::item_aad;
    crate::library::LogEntry, Log, LogId, aad::library::log_aad;
    crate::tracker::Tracker, Tracker, TrackerId, aad::trackers::tracker_aad;
    crate::tracker::Reading, Reading, ReadingId, aad::trackers::reading_aad;
    crate::purpose::Area, Area, AreaId, aad::purpose::area_aad;
    crate::purpose::Goal, Goal, GoalId, aad::purpose::goal_aad;
    crate::routine::Routine, Routine, RoutineId, aad::routines::routine_aad;
    crate::routine::RoutineRun, RoutineRun, RoutineRunId, aad::routines::run_aad;
    crate::job::Job, Job, JobId, aad::jobs::job_aad;
    crate::proposal::Proposal, Proposal, ProposalId, aad::proposals::proposal_aad;
    crate::agent::Conversation, Conversation, ConversationId, aad::agent::conversation_aad;
    crate::agent::Message, Message, MessageId, aad::agent::message_aad;
    crate::agent::Memory, Memory, MemoryId, aad::agent::memory_aad;
    crate::agent::Skill, Skill, SkillId, aad::agent::skill_aad;
    crate::agent::topics::MemoryTopic, MemoryTopic, crate::id::MemoryTopicId, aad::agent::memory_topic_aad;
    crate::agent::changes::Change, Change, crate::id::ChangeId, aad::agent::change_aad;
    crate::account::Account, Account, AccountId, aad::accounts::account_aad;
    crate::mail::Mailbox, Mailbox, MailboxId, aad::mail::mailbox_aad;
    crate::mail::Message, MailMessage, MailMessageId, aad::mail::message_aad;
    crate::mail::Thread, Thread, ThreadId, aad::mail::thread_aad;
    crate::mail::Draft, Draft, DraftId, aad::mail::draft_aad;
    crate::mail::Op, Op, OpId, aad::mail::op_aad;
    crate::meeting::Recording, Recording, RecordingId, crate::meeting::recording_aad;
    crate::meeting::Transcript, Transcript, TranscriptId, crate::meeting::transcript_aad;
    crate::meeting::Voiceprint, Voiceprint, VoiceprintId, crate::meeting::voiceprint_aad;
    crate::news::NewsSource, NewsSource, NewsSourceId, aad::news::source_aad;
    crate::news::Story, Story, StoryId, aad::news::story_aad;
    crate::writing::WritingAssist, WritingAssist, WritingId, aad::writing::writing_assist_aad;
    crate::money::BankLink, BankLink, crate::id::BankLinkId, aad::money::bank_link_aad;
    crate::money::BankAccount, BankAccount, crate::id::BankAccountId, aad::money::bank_account_aad;
    crate::money::Txn, Txn, crate::id::TxnId, aad::money::txn_aad;
    crate::money::MoneyCategory, MoneyCategory, crate::id::MoneyCategoryId, aad::money::money_category_aad;
    crate::money::MoneyRule, MoneyRule, crate::id::MoneyRuleId, aad::money::money_rule_aad;
    crate::screentime::ScreenApp, ScreenApp, crate::id::ScreenAppId, aad::screentime::screen_app_aad;
    crate::screentime::ScreenCategory, ScreenCategory, crate::id::ScreenCategoryId, aad::screentime::screen_category_aad;
    crate::files::FileEntry, File, crate::id::FileId, aad::files::file_aad;
    crate::files::Album, Album, crate::id::AlbumId, aad::files::album_aad;
    crate::health::HealthSource, HealthSource, crate::id::HealthSourceId, aad::health::health_source_aad;
    crate::health::Workout, Workout, crate::id::WorkoutId, aad::health::workout_aad;
    crate::health::Medication, Medication, crate::id::MedicationId, aad::health::medication_aad;
    crate::health::Dose, Dose, crate::id::DoseId, aad::health::dose_aad;
    crate::health::Condition, Condition, crate::id::ConditionId, aad::health::condition_aad;
    crate::health::LabResult, LabResult, crate::id::LabResultId, aad::health::lab_result_aad;
    crate::health::HealthDocument, HealthDocument, crate::id::HealthDocumentId, aad::health::health_document_aad;
    crate::health::Allergy, Allergy, crate::id::AllergyId, aad::health::allergy_aad;
    crate::health::Food, Food, crate::id::FoodId, aad::health::food_aad;
    crate::health::Meal, Meal, crate::id::MealId, aad::health::meal_aad;
    crate::health::BodyCheckin, BodyCheckin, crate::id::BodyCheckinId, aad::health::body_checkin_aad;
    crate::health::HealthEntry, HealthEntry, crate::id::HealthEntryId, aad::health::health_entry_aad;
    crate::practice::PracticeTopic, PracticeTopic, crate::id::PracticeTopicId, aad::practice::practice_topic_aad;
    crate::practice::PracticeItem, PracticeItem, crate::id::PracticeItemId, aad::practice::practice_item_aad;
    crate::board::custom::CustomCard, CustomCard, crate::id::CustomCardId, aad::boards::custom_card_aad;
    crate::sitting::Sitting, Sitting, crate::id::SittingId, aad::sittings::sitting_aad;
    crate::sitting::SavedSession, SavedSession, crate::id::SavedSessionId, aad::sittings::saved_session_aad;
    crate::learning::LearningCase, LearningCase, crate::id::LearningCaseId, aad::learning::learning_case_aad;
    crate::activity::Activity, Activity, crate::id::ActivityId, aad::activity::activity_aad;
}

#[cfg(test)]
mod tests {
    //! Ties [`RecordKind::aad_word`] to every [`RecordDescriptor::aad`],
    //! for a fixed id, so the two cannot drift from each other. This is
    //! *not* a repeat of `crates/jatayu-core/tests/pinned_strings.rs`:
    //! that file pins each `*_aad` function's literal output against a
    //! hand-typed string; this checks that going through the descriptor
    //! produces exactly what `aad_word` says it will, which is the thing
    //! that could actually break if a phase-6 impl below named the wrong
    //! `RecordKind` variant or called the wrong `*_aad` function.
    use super::*;

    const FIXED: &str = "01234567-89ab-cdef-0123-456789abcdef";

    fn id<T: From<uuid::Uuid>>() -> T {
        T::from(uuid::Uuid::parse_str(FIXED).unwrap())
    }

    fn check<R: RecordDescriptor>(rid: R::Id) {
        assert_eq!(
            R::aad(rid),
            format!("jatayu.{}.v1:{rid}", R::KIND.aad_word()).into_bytes(),
            "{:?}",
            R::KIND
        );
    }

    #[test]
    fn every_record_descriptor_aad_matches_its_kinds_aad_word() {
        check::<crate::model::Journal>(id());
        check::<crate::model::Entry>(id());
        check::<crate::note::Note>(id());
        check::<crate::template::Template>(id());
        check::<crate::task::Project>(id());
        check::<crate::task::Task>(id());
        check::<crate::task::TimeBlock>(id());
        check::<crate::calendar::Calendar>(id());
        check::<crate::calendar::Event>(id());
        check::<crate::library::Kind>(id());
        check::<crate::library::Item>(id());
        check::<crate::library::LogEntry>(id());
        check::<crate::tracker::Tracker>(id());
        check::<crate::tracker::Reading>(id());
        check::<crate::purpose::Area>(id());
        check::<crate::purpose::Goal>(id());
        check::<crate::routine::Routine>(id());
        check::<crate::routine::RoutineRun>(id());
        check::<crate::job::Job>(id());
        check::<crate::proposal::Proposal>(id());
        check::<crate::agent::Conversation>(id());
        check::<crate::agent::Message>(id());
        check::<crate::agent::Memory>(id());
        check::<crate::agent::Skill>(id());
        check::<crate::agent::topics::MemoryTopic>(id());
        check::<crate::agent::changes::Change>(id());
        check::<crate::account::Account>(id());
        check::<crate::mail::Mailbox>(id());
        check::<crate::mail::Message>(id());
        check::<crate::mail::Thread>(id());
        check::<crate::mail::Draft>(id());
        check::<crate::mail::Op>(id());
        check::<crate::meeting::Recording>(id());
        check::<crate::meeting::Transcript>(id());
        check::<crate::meeting::Voiceprint>(id());
        check::<crate::news::NewsSource>(id());
        check::<crate::news::Story>(id());
        check::<crate::writing::WritingAssist>(id());
        check::<crate::money::BankLink>(id());
        check::<crate::money::BankAccount>(id());
        check::<crate::money::Txn>(id());
        check::<crate::money::MoneyCategory>(id());
        check::<crate::money::MoneyRule>(id());
        check::<crate::screentime::ScreenApp>(id());
        check::<crate::screentime::ScreenCategory>(id());
        check::<crate::files::FileEntry>(id());
        check::<crate::files::Album>(id());
        check::<crate::health::HealthSource>(id());
        check::<crate::health::Workout>(id());
        check::<crate::health::Medication>(id());
        check::<crate::health::Dose>(id());
        check::<crate::health::Condition>(id());
        check::<crate::health::LabResult>(id());
        check::<crate::health::HealthDocument>(id());
        check::<crate::health::Allergy>(id());
        check::<crate::health::Food>(id());
        check::<crate::health::Meal>(id());
        check::<crate::health::BodyCheckin>(id());
        check::<crate::health::HealthEntry>(id());
        check::<crate::practice::PracticeTopic>(id());
        check::<crate::practice::PracticeItem>(id());
        check::<crate::board::custom::CustomCard>(id());
        check::<crate::sitting::Sitting>(id());
        check::<crate::sitting::SavedSession>(id());
        check::<crate::learning::LearningCase>(id());
        check::<crate::activity::Activity>(id());
    }

    #[test]
    fn not_found_noun_matches_aad_word_except_the_two_exceptions() {
        for &kind in RecordKind::ALL {
            if kind == RecordKind::MailMessage {
                assert_eq!(kind.not_found_noun(), "message");
                assert_eq!(kind.aad_word(), "mail_message");
            } else if kind == RecordKind::Area {
                assert_eq!(kind.not_found_noun(), "area");
                assert_eq!(kind.aad_word(), "role");
            } else if kind == RecordKind::Sitting {
                assert_eq!(kind.not_found_noun(), "session");
            } else if kind == RecordKind::LearningCase {
                assert_eq!(kind.not_found_noun(), "thing learned from");
            } else if matches!(
                kind,
                RecordKind::PracticeTopic
                    | RecordKind::PracticeItem
                    | RecordKind::CustomCard
                    | RecordKind::SavedSession
            ) {
                assert_eq!(kind.not_found_noun(), kind.aad_word().replace('_', " "));
            } else {
                assert_eq!(kind.not_found_noun(), kind.aad_word(), "{kind:?}");
            }
        }
    }
}
