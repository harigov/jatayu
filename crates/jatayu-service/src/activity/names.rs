//! What a record is called, and which app it is in, for a line that says what
//! was done to it.

use jatayu_core::Vault;
use jatayu_core::measure::Access;
use jatayu_core::record::RecordKind;

/// What the record is called now, or `None` when there is none. A record with
/// no name of its own answers with an empty one, and so does one whose words
/// are not for this list: mail, which an account can keep from Jatayu; what a
/// memory or a piece of writing help says; a file that is encrypted.
///
/// `None` as well where finding one means opening all there have ever been
/// (doses, meals, mood entries) or there is no way to ask for one. A command
/// about those says a sentence of its own, as a delete with no name is not
/// written down and a save with none reads as added. Blocking.
pub(crate) fn name_of(vault: &Vault, kind: RecordKind, id: &str) -> Option<String> {
    let everything = Access::everything();
    match kind {
        RecordKind::Journal => vault.journal(id.parse().ok()?).ok().map(|j| j.name),
        RecordKind::Entry => vault.entry(id.parse().ok()?).ok().map(|e| e.title),
        RecordKind::Note => vault.note(id.parse().ok()?).ok().map(|n| n.title),
        RecordKind::Template => vault.template(id.parse().ok()?).ok().map(|t| t.name),
        RecordKind::Project => vault.project(id.parse().ok()?).ok().map(|p| p.name),
        RecordKind::Task => vault.task(id.parse().ok()?).ok().map(|t| t.title),
        RecordKind::Block => vault.block(id.parse().ok()?).ok().map(|b| b.title),
        RecordKind::Calendar => vault.calendar(id.parse().ok()?).ok().map(|c| c.name),
        RecordKind::Event => vault.event(id.parse().ok()?).ok().map(|e| e.title),
        RecordKind::Kind => vault.kind(id.parse().ok()?).ok().map(|k| k.name),
        RecordKind::Item => vault.item(id.parse().ok()?).ok().map(|i| i.title),
        // A log entry is known by what it is about.
        RecordKind::Log => {
            let log = vault.log(id.parse().ok()?).ok()?;
            Some(vault.item(log.item_id).map(|i| i.title).unwrap_or_default())
        }
        RecordKind::Tracker => vault.tracker(&everything, id.parse().ok()?).ok().map(|t| t.name),
        RecordKind::Reading => {
            let reading = vault.reading(&everything, id.parse().ok()?).ok()?;
            let tracker = vault.tracker(&everything, reading.tracker_id);
            Some(tracker.map(|t| t.name).unwrap_or_default())
        }
        RecordKind::Area => vault.area(id.parse().ok()?).ok().map(|a| a.name),
        RecordKind::Goal => vault.goal(id.parse().ok()?).ok().map(|g| g.title),
        RecordKind::Routine => vault.routine(id.parse().ok()?).ok().map(|r| r.name),
        RecordKind::RoutineRun => vault.run(id.parse().ok()?).ok().map(|r| r.routine_name),
        RecordKind::Job => vault.job(id.parse().ok()?).ok().map(|j| j.title()),
        RecordKind::Proposal => vault.proposal(id.parse().ok()?).ok().map(|p| p.caption),
        RecordKind::Conversation => vault.conversation(id.parse().ok()?).ok().map(|c| c.title),
        RecordKind::Memory => {
            vault.memories().ok()?.iter().find(|m| m.id.to_string() == id).map(|_| String::new())
        }
        RecordKind::Skill => {
            vault.skills().ok()?.into_iter().find(|s| s.id.to_string() == id).map(|s| s.name)
        }
        RecordKind::MemoryTopic => {
            vault.memory_topics().ok()?.into_iter().find(|t| t.id.to_string() == id).map(|t| t.name)
        }
        RecordKind::Change => vault.change(id.parse().ok()?).ok().map(|c| c.summary),
        RecordKind::Account => vault.account(id.parse().ok()?).ok().map(|a| a.address),
        RecordKind::Mailbox => vault.mailbox(id.parse().ok()?).ok().map(|m| m.remote_name),
        RecordKind::MailMessage => vault.mail_message(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Thread => vault.thread(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Draft => vault.draft(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Op => vault.op(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Recording => vault.recording(id.parse().ok()?).ok().map(|r| r.title),
        RecordKind::Transcript => vault.transcript(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Voiceprint => vault.voiceprint(id.parse().ok()?).ok().map(|v| v.name),
        RecordKind::NewsSource => vault.news_source(id.parse().ok()?).ok().map(|s| s.title),
        RecordKind::Story => vault.story(id.parse().ok()?).ok().map(|s| s.title),
        RecordKind::WritingAssist => {
            vault.writing_assist(id.parse().ok()?).ok().map(|_| String::new())
        }
        RecordKind::BankLink => vault.bank_link(id.parse().ok()?).ok().map(|l| l.name),
        RecordKind::BankAccount => vault.bank_account(id.parse().ok()?).ok().map(|a| a.name),
        RecordKind::Txn => vault
            .transaction(id.parse().ok()?)
            .ok()
            .map(|t| if t.payee_override.is_empty() { t.payee } else { t.payee_override }),
        RecordKind::MoneyCategory => vault
            .money_categories()
            .ok()?
            .into_iter()
            .find(|c| c.id.to_string() == id)
            .map(|c| c.name),
        RecordKind::MoneyRule => {
            vault.money_rules().ok()?.into_iter().find(|r| r.id.to_string() == id).map(|r| r.text)
        }
        RecordKind::ScreenCategory => vault
            .screen_categories()
            .ok()?
            .into_iter()
            .find(|c| c.id.to_string() == id)
            .map(|c| c.name),
        RecordKind::File => vault
            .file(id.parse().ok()?)
            .ok()
            .map(|f| if f.is_sealed() { String::new() } else { f.name }),
        RecordKind::Album => vault
            .albums()
            .ok()?
            .into_iter()
            .find(|a| a.album.id.to_string() == id)
            .map(|a| a.album.name),
        RecordKind::HealthSource => vault.health_source(id.parse().ok()?).ok().map(|s| s.name),
        RecordKind::Workout => vault.workout_detail(id.parse().ok()?).ok().map(|d| d.workout.name),
        RecordKind::Medication => vault.get_medication(id.parse().ok()?).ok().map(|m| m.name),
        RecordKind::Condition => vault.get_condition(id.parse().ok()?).ok().map(|c| c.name),
        RecordKind::LabResult => {
            vault.list_labs(None).ok()?.into_iter().find(|l| l.id.to_string() == id).map(|l| l.name)
        }
        RecordKind::HealthDocument => {
            vault.get_health_document(id.parse().ok()?).ok().map(|d| d.title)
        }
        RecordKind::Allergy => vault
            .list_allergies()
            .ok()?
            .into_iter()
            .find(|a| a.id.to_string() == id)
            .map(|a| a.substance),
        RecordKind::Food => {
            vault.list_foods("").ok()?.into_iter().find(|f| f.id.to_string() == id).map(|f| f.name)
        }
        RecordKind::BodyCheckin => vault
            .list_body_checkins(None, None)
            .ok()?
            .iter()
            .find(|c| c.id.to_string() == id)
            .map(|_| String::new()),
        RecordKind::PracticeTopic => vault.practice_topic(id.parse().ok()?).ok().map(|t| t.name),
        RecordKind::PracticeItem => {
            vault.practice_item(id.parse().ok()?).ok().map(|_| String::new())
        }
        RecordKind::CustomCard => vault.custom_card(id.parse().ok()?).ok().map(|c| c.name),
        RecordKind::Sitting => vault.sitting(id.parse().ok()?).ok().map(|s| s.name),
        RecordKind::SavedSession => vault.saved_session(id.parse().ok()?).ok().map(|s| s.name),
        RecordKind::Activity => vault.activity(id.parse().ok()?).ok().map(|_| String::new()),
        RecordKind::Message
        | RecordKind::Observation
        | RecordKind::ScreenApp
        | RecordKind::Dose
        | RecordKind::Meal
        | RecordKind::HealthEntry
        | RecordKind::LearningCase => None,
    }
}

/// The app a record is in, as the interface names its sections; empty for one
/// that is in none.
pub(crate) fn app_of(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Journal | RecordKind::Entry | RecordKind::Tracker | RecordKind::Reading => {
            "journal"
        }
        RecordKind::Note
        | RecordKind::Template
        | RecordKind::Recording
        | RecordKind::Transcript
        | RecordKind::Voiceprint => "notes",
        RecordKind::Task
        | RecordKind::Project
        | RecordKind::Block
        | RecordKind::Goal
        | RecordKind::Area => "todo",
        RecordKind::Calendar | RecordKind::Event => "calendar",
        RecordKind::Kind | RecordKind::Item | RecordKind::Log => "library",
        RecordKind::Mailbox
        | RecordKind::MailMessage
        | RecordKind::Thread
        | RecordKind::Draft
        | RecordKind::Op => "mail",
        RecordKind::NewsSource | RecordKind::Story => "feed",
        RecordKind::BankLink
        | RecordKind::BankAccount
        | RecordKind::Txn
        | RecordKind::MoneyCategory
        | RecordKind::MoneyRule => "money",
        RecordKind::ScreenApp | RecordKind::ScreenCategory => "screentime",
        RecordKind::File | RecordKind::Album => "files",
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
        | RecordKind::HealthEntry => "health",
        RecordKind::PracticeTopic | RecordKind::PracticeItem => "practice",
        RecordKind::CustomCard => "overview",
        RecordKind::Routine
        | RecordKind::RoutineRun
        | RecordKind::Job
        | RecordKind::Proposal
        | RecordKind::Conversation
        | RecordKind::Message
        | RecordKind::Memory
        | RecordKind::Skill
        | RecordKind::MemoryTopic
        | RecordKind::Change => "assistant",
        // In settings, in several apps, or in none.
        RecordKind::Account
        | RecordKind::Observation
        | RecordKind::WritingAssist
        | RecordKind::Sitting
        | RecordKind::SavedSession
        | RecordKind::LearningCase
        | RecordKind::Activity => "",
    }
}
