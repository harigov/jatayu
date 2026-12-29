//! The label each record's ciphertext is bound under.
//!
//! Here, beside [`RecordKind`](super::RecordKind), rather than with the store
//! traits: a record's identity is part of the record model, which must not
//! depend on storage. Each store module re-exports its own, so a label is
//! still found beside the trait that seals under it. One module per store
//! module, because two of them have a `message_aad`.
//!
//! These are bytes on disk. `tests/pinned_strings.rs` holds every one of them.

use crate::id::{EntryId, JournalId};

/// Associated data bound into an entry's ciphertext.
///
/// Binding the id means a sealed payload only ever decrypts in the row it
/// was written to; copying entry A's bytes over entry B yields a decryption
/// failure instead of silently swapped content.
pub fn entry_aad(id: EntryId) -> Vec<u8> {
    format!("jatayu.entry.v1:{id}").into_bytes()
}

pub fn journal_aad(id: JournalId) -> Vec<u8> {
    format!("jatayu.journal.v1:{id}").into_bytes()
}

pub mod notes {
    use crate::id::{NoteId, TemplateId};

    /// Additional authenticated data for a sealed note payload.
    pub fn note_aad(id: NoteId) -> Vec<u8> {
        format!("jatayu.note.v1:{id}").into_bytes()
    }

    /// Additional authenticated data for a sealed template.
    pub fn template_aad(id: TemplateId) -> Vec<u8> {
        format!("jatayu.template.v1:{id}").into_bytes()
    }
}

pub mod tasks {
    use crate::id::{BlockId, ProjectId, TaskId};

    /// Associated data bound into a project's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn project_aad(id: ProjectId) -> Vec<u8> {
        format!("jatayu.project.v1:{id}").into_bytes()
    }

    pub fn task_aad(id: TaskId) -> Vec<u8> {
        format!("jatayu.task.v1:{id}").into_bytes()
    }

    pub fn block_aad(id: BlockId) -> Vec<u8> {
        format!("jatayu.block.v1:{id}").into_bytes()
    }
}

pub mod calendars {
    use crate::id::{CalendarId, EventId};

    /// Associated data bound into a calendar's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn calendar_aad(id: CalendarId) -> Vec<u8> {
        format!("jatayu.calendar.v1:{id}").into_bytes()
    }

    pub fn event_aad(id: EventId) -> Vec<u8> {
        format!("jatayu.event.v1:{id}").into_bytes()
    }
}

pub mod library {
    use crate::id::{ItemId, KindId, LogId};

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn kind_aad(id: KindId) -> Vec<u8> {
        format!("jatayu.kind.v1:{id}").into_bytes()
    }

    pub fn item_aad(id: ItemId) -> Vec<u8> {
        format!("jatayu.item.v1:{id}").into_bytes()
    }

    pub fn log_aad(id: LogId) -> Vec<u8> {
        format!("jatayu.log.v1:{id}").into_bytes()
    }
}

pub mod trackers {
    use crate::id::{ReadingId, TrackerId};

    /// Associated data binding a reading's ciphertext to its row. See
    /// [`entry_aad`](super::entry_aad).
    pub fn reading_aad(id: ReadingId) -> Vec<u8> {
        format!("jatayu.reading.v1:{id}").into_bytes()
    }

    /// Associated data binding a tracker definition's ciphertext to its row.
    pub fn tracker_aad(id: TrackerId) -> Vec<u8> {
        format!("jatayu.tracker.v1:{id}").into_bytes()
    }
}

pub mod purpose {
    use crate::id::{AreaId, GoalId};

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    ///
    /// Says `role`, not `area`: areas were roles when the first of them was
    /// sealed, and this label is bound into every one of those ciphertexts. It
    /// can never change -- see `tests/pinned_strings.rs`.
    pub fn area_aad(id: AreaId) -> Vec<u8> {
        format!("jatayu.role.v1:{id}").into_bytes()
    }

    pub fn goal_aad(id: GoalId) -> Vec<u8> {
        format!("jatayu.goal.v1:{id}").into_bytes()
    }
}

pub mod routines {
    use crate::id::{RoutineId, RoutineRunId};

    /// Additional authenticated data for a sealed routine payload.
    pub fn routine_aad(id: RoutineId) -> Vec<u8> {
        format!("jatayu.routine.v1:{id}").into_bytes()
    }

    /// The same, for a run.
    pub fn run_aad(id: RoutineRunId) -> Vec<u8> {
        format!("jatayu.run.v1:{id}").into_bytes()
    }
}

pub mod jobs {
    use crate::id::JobId;

    /// Additional authenticated data for a sealed job payload.
    pub fn job_aad(id: JobId) -> Vec<u8> {
        format!("jatayu.job.v1:{id}").into_bytes()
    }
}

pub mod proposals {
    use crate::id::ProposalId;

    /// Additional authenticated data for a sealed proposal.
    pub fn proposal_aad(id: ProposalId) -> Vec<u8> {
        format!("jatayu.proposal.v1:{id}").into_bytes()
    }
}

pub mod agent {
    use crate::id::{ChangeId, ConversationId, MemoryId, MemoryTopicId, MessageId, SkillId};

    /// Associated data binding a conversation's ciphertext to its row. See
    /// [`entry_aad`](super::entry_aad).
    pub fn conversation_aad(id: ConversationId) -> Vec<u8> {
        format!("jatayu.conversation.v1:{id}").into_bytes()
    }

    pub fn message_aad(id: MessageId) -> Vec<u8> {
        format!("jatayu.message.v1:{id}").into_bytes()
    }

    pub fn memory_aad(id: MemoryId) -> Vec<u8> {
        format!("jatayu.memory.v1:{id}").into_bytes()
    }

    pub fn skill_aad(id: SkillId) -> Vec<u8> {
        format!("jatayu.skill.v1:{id}").into_bytes()
    }

    pub fn memory_topic_aad(id: MemoryTopicId) -> Vec<u8> {
        format!("jatayu.memory_topic.v1:{id}").into_bytes()
    }

    pub fn change_aad(id: ChangeId) -> Vec<u8> {
        format!("jatayu.change.v1:{id}").into_bytes()
    }
}

pub mod accounts {
    use crate::id::AccountId;

    /// Associated data an account's sealed payload is bound to. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their own id.
    pub fn account_aad(id: AccountId) -> Vec<u8> {
        format!("jatayu.account.v1:{id}").into_bytes()
    }
}

pub mod mail {
    use crate::id::{DraftId, MailMessageId, MailboxId, OpId, ThreadId};

    pub fn mailbox_aad(id: MailboxId) -> Vec<u8> {
        format!("jatayu.mailbox.v1:{id}").into_bytes()
    }

    pub fn message_aad(id: MailMessageId) -> Vec<u8> {
        format!("jatayu.mail_message.v1:{id}").into_bytes()
    }

    pub fn thread_aad(id: ThreadId) -> Vec<u8> {
        format!("jatayu.thread.v1:{id}").into_bytes()
    }

    pub fn draft_aad(id: DraftId) -> Vec<u8> {
        format!("jatayu.draft.v1:{id}").into_bytes()
    }

    pub fn op_aad(id: OpId) -> Vec<u8> {
        format!("jatayu.op.v1:{id}").into_bytes()
    }
}

pub mod news {
    use crate::id::{NewsSourceId, StoryId};

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn source_aad(id: NewsSourceId) -> Vec<u8> {
        format!("jatayu.news_source.v1:{id}").into_bytes()
    }

    pub fn story_aad(id: StoryId) -> Vec<u8> {
        format!("jatayu.story.v1:{id}").into_bytes()
    }
}

pub mod writing {
    use crate::id::WritingId;

    /// Additional authenticated data for a sealed writing-assist payload.
    pub fn writing_assist_aad(id: WritingId) -> Vec<u8> {
        format!("jatayu.writing_assist.v1:{id}").into_bytes()
    }
}

pub mod money {
    use crate::id::{BankAccountId, BankLinkId, MoneyCategoryId, MoneyRuleId, TxnId};

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn bank_link_aad(id: BankLinkId) -> Vec<u8> {
        format!("jatayu.bank_link.v1:{id}").into_bytes()
    }

    pub fn bank_account_aad(id: BankAccountId) -> Vec<u8> {
        format!("jatayu.bank_account.v1:{id}").into_bytes()
    }

    pub fn txn_aad(id: TxnId) -> Vec<u8> {
        format!("jatayu.txn.v1:{id}").into_bytes()
    }

    pub fn money_category_aad(id: MoneyCategoryId) -> Vec<u8> {
        format!("jatayu.money_category.v1:{id}").into_bytes()
    }

    pub fn money_rule_aad(id: MoneyRuleId) -> Vec<u8> {
        format!("jatayu.money_rule.v1:{id}").into_bytes()
    }
}

pub mod screentime {
    use crate::id::{ScreenAppId, ScreenCategoryId};

    pub fn screen_app_aad(id: ScreenAppId) -> Vec<u8> {
        format!("jatayu.screen_app.v1:{id}").into_bytes()
    }

    pub fn screen_category_aad(id: ScreenCategoryId) -> Vec<u8> {
        format!("jatayu.screen_category.v1:{id}").into_bytes()
    }
}

pub mod files {
    use crate::id::{AlbumId, FileId};

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    /// Every record kind's label is in the `jatayu.<word>.v1` family -- see
    /// [`RecordKind::aad_word`].
    ///
    /// [`RecordKind::aad_word`]: crate::record::RecordKind::aad_word
    pub fn file_aad(id: FileId) -> Vec<u8> {
        format!("jatayu.file.v1:{id}").into_bytes()
    }

    pub fn album_aad(id: AlbumId) -> Vec<u8> {
        format!("jatayu.album.v1:{id}").into_bytes()
    }
}

pub mod health {
    use crate::id::{
        AllergyId, BodyCheckinId, ConditionId, DoseId, FoodId, HealthDocumentId, HealthEntryId,
        HealthSourceId, LabResultId, MealId, MedicationId, WorkoutId,
    };

    /// Associated data bound into a record's ciphertext. See
    /// [`entry_aad`](super::entry_aad) for why records are bound to their id.
    pub fn health_source_aad(id: HealthSourceId) -> Vec<u8> {
        format!("jatayu.health_source.v1:{id}").into_bytes()
    }

    pub fn workout_aad(id: WorkoutId) -> Vec<u8> {
        format!("jatayu.workout.v1:{id}").into_bytes()
    }

    pub fn medication_aad(id: MedicationId) -> Vec<u8> {
        format!("jatayu.medication.v1:{id}").into_bytes()
    }

    pub fn dose_aad(id: DoseId) -> Vec<u8> {
        format!("jatayu.dose.v1:{id}").into_bytes()
    }

    pub fn condition_aad(id: ConditionId) -> Vec<u8> {
        format!("jatayu.condition.v1:{id}").into_bytes()
    }

    pub fn lab_result_aad(id: LabResultId) -> Vec<u8> {
        format!("jatayu.lab_result.v1:{id}").into_bytes()
    }

    pub fn health_document_aad(id: HealthDocumentId) -> Vec<u8> {
        format!("jatayu.health_document.v1:{id}").into_bytes()
    }

    pub fn allergy_aad(id: AllergyId) -> Vec<u8> {
        format!("jatayu.allergy.v1:{id}").into_bytes()
    }

    pub fn food_aad(id: FoodId) -> Vec<u8> {
        format!("jatayu.food.v1:{id}").into_bytes()
    }

    pub fn meal_aad(id: MealId) -> Vec<u8> {
        format!("jatayu.meal.v1:{id}").into_bytes()
    }

    pub fn body_checkin_aad(id: BodyCheckinId) -> Vec<u8> {
        format!("jatayu.body_checkin.v1:{id}").into_bytes()
    }

    pub fn health_entry_aad(id: HealthEntryId) -> Vec<u8> {
        format!("jatayu.health_entry.v1:{id}").into_bytes()
    }
}

pub mod practice {
    use crate::id::{PracticeItemId, PracticeTopicId};

    /// The label a topic is sealed under.
    pub fn practice_topic_aad(id: PracticeTopicId) -> Vec<u8> {
        format!("jatayu.practice_topic.v1:{id}").into_bytes()
    }

    /// The label an item is sealed under.
    pub fn practice_item_aad(id: PracticeItemId) -> Vec<u8> {
        format!("jatayu.practice_item.v1:{id}").into_bytes()
    }
}

pub mod sittings {
    use crate::id::{SavedSessionId, SittingId};

    /// The label one doing of a session is sealed under.
    pub fn sitting_aad(id: SittingId) -> Vec<u8> {
        format!("jatayu.sitting.v1:{id}").into_bytes()
    }

    /// The label a saved session is sealed under.
    pub fn saved_session_aad(id: SavedSessionId) -> Vec<u8> {
        format!("jatayu.saved_session.v1:{id}").into_bytes()
    }
}

pub mod boards {
    use crate::id::CustomCardId;

    /// The label a custom card is sealed under. The pages it is placed on are
    /// one record of their own: see `crate::board::boards_aad`.
    pub fn custom_card_aad(id: CustomCardId) -> Vec<u8> {
        format!("jatayu.custom_card.v1:{id}").into_bytes()
    }
}

pub mod learning {
    use crate::id::LearningCaseId;
    use crate::learning::Learnable;

    /// The label what one prompt has learned is sealed under: there is one
    /// such record a prompt, so the prompt is its id.
    pub fn learned_aad(prompt: Learnable) -> Vec<u8> {
        format!("jatayu.learned.v1:{}", prompt.as_str()).into_bytes()
    }

    /// The label one case is sealed under.
    pub fn learning_case_aad(id: LearningCaseId) -> Vec<u8> {
        format!("jatayu.learning_case.v1:{id}").into_bytes()
    }
}

pub mod activity {
    use crate::id::ActivityId;

    /// The label one line of what happened is sealed under.
    pub fn activity_aad(id: ActivityId) -> Vec<u8> {
        format!("jatayu.activity.v1:{id}").into_bytes()
    }

    /// The label how long they are kept is sealed under: a singleton.
    pub fn activity_book_aad() -> Vec<u8> {
        b"jatayu.activity-book.v1".to_vec()
    }
}
