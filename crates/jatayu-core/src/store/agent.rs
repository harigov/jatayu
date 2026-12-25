//! Storage for the assistant: its settings, its threads, and what it was
//! asked to remember.
//!
//! # Why this is a sixth trait
//!
//! The same reason [`TaskStore`](super::tasks::TaskStore) is a second one and
//! [`TrackerStore`](super::trackers::TrackerStore) a fifth: a backend that
//! stores journals as a tree of Markdown files has no good answer for a chat
//! transcript, and folding this into [`JournalStore`](super::JournalStore)
//! would oblige it to invent one. So the assistant is reached through
//! [`JournalStore::agent`](super::JournalStore::agent), which returns `None`
//! by default, and the interface reads
//! [`Capabilities::agent`](super::Capabilities::agent) to know whether to
//! offer the panel at all.
//!
//! # Everything here is sealed
//!
//! Unusually for this codebase, *no* part of a message is left in the clear —
//! not even a length. The other domains keep a few columns readable so an
//! index can be built on them: a reading's value, an item's rating, a task's
//! due date. There is no equivalent here. Nobody queries "messages between
//! 40 and 60 words"; the only questions asked of this table are "this
//! thread, in order" and "the newest threads", which `conversation_id` and a
//! timestamp answer on their own.
//!
//! That leaves the database saying that a conversation happened, when, and
//! how many turns it took — and nothing whatsoever about what was in it. The
//! same is true of a memory, whose whole content is one sentence about the
//! person, and of a skill, whose name, description and instructions are a
//! process somebody wrote out in their own words.
//!
//! # The API key is a secret, not a setting
//!
//! [`AgentStore::put_secret`] existed as a separate pair of methods rather
//! than as a field on [`AgentSettings`] so that the credential had a
//! different *shape* from the configuration and could not be handed out by
//! accident. The keys have since moved to the
//! [`SecretStore`](super::secrets::SecretStore), one per model endpoint --
//! see [`crate::llm`] -- on the same principle; what is left here is the
//! old singleton, read once to be carried over.

use crate::agent::changes::{Change, ChangeQuery};
use crate::agent::topics::MemoryTopic;
use crate::agent::{AgentSettings, Conversation, Memory, Message, Skill};
use crate::error::Result;
use crate::id::{ChangeId, ConversationId, MemoryId, MemoryTopicId, MessageId, SkillId};
pub use crate::record::aad::agent::{
    change_aad, conversation_aad, memory_aad, memory_topic_aad, message_aad, skill_aad,
};
use serde::{Deserialize, Serialize};

/// Filter for [`AgentStore::list_conversations`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConversationQuery {
    /// Cap on how many threads come back, newest first. `None` means all of
    /// them — which the history pane never wants and an export always does.
    pub limit: Option<u32>,
    /// Skip this many, for a history pane that pages.
    pub offset: u32,
    /// Leave out the transcripts of routine runs.
    ///
    /// Filtered after the rows are open rather than by a column, because the
    /// pointer lives inside the payload -- and this list decrypts every row
    /// for its title regardless. It is what keeps a week of morning briefs out
    /// of a list of conversations somebody actually had.
    #[serde(default)]
    pub chats_only: bool,
    /// Only everyday chats ([`Conversation::is_regular`]): no transcripts, no
    /// pinned chats, not the assistant's own.
    #[serde(default)]
    pub regular_only: bool,
    /// Every pinned chat as well, after the page of the others, however long
    /// ago it was last used: one kept at hand must not drop out of a list of
    /// the newest fifty. The limit and offset are the others' alone.
    #[serde(default)]
    pub with_pinned: bool,
}

impl ConversationQuery {
    /// The `n` most recently used threads. What the history pane opens with.
    pub fn recent(n: u32) -> Self {
        Self { limit: Some(n), ..Self::default() }
    }

    /// The `n` most recent threads somebody actually typed into.
    pub fn chats(n: u32) -> Self {
        Self { limit: Some(n), chats_only: true, ..Self::default() }
    }

    /// Whether answering needs the rows opened: what is asked about lives
    /// inside the sealed payload, so a store can order by itself but not page.
    pub fn reads_payload(&self) -> bool {
        self.chats_only || self.regular_only || self.with_pinned
    }

    /// Does this conversation pass the filter? `chats_only` keeps the threads
    /// somebody actually typed into, which is exactly the ones with no
    /// routine run behind them; `regular_only` the everyday ones of those.
    pub fn matches(&self, c: &Conversation) -> bool {
        (!self.chats_only || c.is_chat()) && (!self.regular_only || c.is_regular())
    }

    /// Filter, sort newest-first and page. The fallback for a backend that
    /// cannot push these into its own query -- which is every backend, since
    /// what they read lives inside the sealed payload -- so a history pane
    /// sees the same list regardless of how much filtering a store did before
    /// handing rows here.
    pub fn apply(&self, mut rows: Vec<Conversation>) -> Vec<Conversation> {
        rows.retain(|c| self.matches(c));
        rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| b.id.cmp(&a.id)));
        let pinned = if self.with_pinned {
            let (pinned, others) = rows.into_iter().partition(|c| c.pin.is_some());
            rows = others;
            pinned
        } else {
            Vec::new()
        };
        let start = (self.offset as usize).min(rows.len());
        rows.drain(..start);
        if let Some(limit) = self.limit {
            rows.truncate(limit as usize);
        }
        rows.extend(pinned);
        rows
    }
}

/// Storage for the assistant domain.
///
/// Synchronous, like every other store in this crate — see
/// [`store`](super) for why, and note that it holds here too: the model call
/// is async and happens in the shell, but *writing down what it said* is a
/// local disk write like any other.
pub trait AgentStore: Send + Sync {
    // ---- settings -------------------------------------------------------

    /// The configuration, or [`AgentSettings::default`] if none was ever
    /// saved.
    ///
    /// Never `Option`. A vault that has never opened the settings pane has a
    /// perfectly good answer to "how is the assistant configured" — it is
    /// off — and making every caller unwrap that would put the default in
    /// four places instead of one.
    ///
    /// Implementations return the record exactly as decoded.
    fn settings(&self) -> Result<AgentSettings>;

    fn put_settings(&self, settings: &AgentSettings) -> Result<()>;

    // ---- the credential -------------------------------------------------
    //
    // The one API key from when the assistant owned the connection. Keys are
    // per endpoint now, in the `SecretStore` -- see `crate::llm` -- and this
    // one is read once, by `Vault::model_settings`, to be carried over to
    // its endpoint and deleted. Nothing writes it any more but a test
    // building a vault in the old shape.

    /// Store the API key, replacing any previous one.
    ///
    /// Sealed with the vault's cipher like every other record, which is the
    /// property that matters: a locked vault is a vault whose assistant
    /// cannot spend money.
    fn put_secret(&self, key: &str) -> Result<()>;

    /// The API key, if one is stored.
    ///
    /// Not reachable from the command surface — there is no path by which
    /// the interface can ask for the key back.
    fn secret(&self) -> Result<Option<String>>;

    /// Forget the key. Distinct from storing an empty one, which would be a
    /// credential that fails at the endpoint instead of a configuration that
    /// says it is incomplete.
    fn delete_secret(&self) -> Result<()>;

    /// Whether a key is stored, without decrypting it.
    fn has_secret(&self) -> Result<bool>;

    // ---- conversations --------------------------------------------------

    /// Threads, most recently updated first.
    fn list_conversations(&self, query: &ConversationQuery) -> Result<Vec<Conversation>>;

    fn get_conversation(&self, id: ConversationId) -> Result<Conversation>;

    fn put_conversation(&self, conversation: &Conversation) -> Result<()>;

    /// Delete a thread and every message in it.
    ///
    /// Memories it produced are deliberately left behind — see
    /// [`crate::id`] for the argument. A memory carries
    /// [`Memory::source_id`](crate::agent::Memory::source_id) pointing at a
    /// thread that may no longer exist, and that dangling pointer is the
    /// correct outcome: "you told me you plan on Sundays" survives you
    /// clearing your chat history.
    fn delete_conversation(&self, id: ConversationId) -> Result<()>;

    // ---- messages -------------------------------------------------------

    /// One thread's turns, oldest first, including tool calls and their
    /// results. The order is the contract: a resumed conversation is replayed
    /// from this and a model handed its own tool calls out of order will
    /// re-run them.
    fn list_messages(&self, id: ConversationId) -> Result<Vec<Message>>;

    fn append_message(&self, message: &Message) -> Result<()>;

    /// Overwrite a message in place.
    ///
    /// Exists for exactly one caller: an assistant turn is written empty when
    /// the stream opens, so the panel has something to render tokens into,
    /// and is rewritten with its final text and tool calls when the stream
    /// closes. Without it a cancelled or crashed stream would leave the
    /// thread with no record that the model ever replied.
    fn put_message(&self, message: &Message) -> Result<()>;

    /// Write `messages` as [`Self::put_message`] would, and `touched` -- the
    /// conversation they belong to, already moved on -- as
    /// [`Self::put_conversation`] would, all together: one commit where the
    /// backend has transactions, rather than one per row. Where they land in
    /// the thread is still their `created_at`, not their order here.
    fn put_messages_touching(
        &self,
        messages: &[Message],
        touched: Option<&Conversation>,
    ) -> Result<()> {
        for message in messages {
            self.put_message(message)?;
        }
        if let Some(conversation) = touched {
            self.put_conversation(conversation)?;
        }
        Ok(())
    }

    fn delete_message(&self, id: MessageId) -> Result<()>;

    /// How many turns a thread holds. Cheaper than listing them, and the
    /// history pane wants only the number.
    fn count_messages(&self, id: ConversationId) -> Result<u64>;

    /// Every blob a message in any conversation holds as an attachment --
    /// the pictures somebody sent the assistant.
    ///
    /// Only [`JournalStore::collect_garbage`] needs this, and it needs all
    /// of it: a picture is in no other record, so one this misses is one the
    /// next sweep deletes while the thread goes on pointing at it.
    ///
    /// The default walks every conversation, chats and routine runs alike,
    /// and every message in each. A backend that can answer more cheaply
    /// may.
    ///
    /// [`JournalStore::collect_garbage`]: super::JournalStore::collect_garbage
    fn attachment_blob_refs(&self) -> Result<Vec<crate::id::BlobId>> {
        let mut refs = Vec::new();
        for conversation in self.list_conversations(&ConversationQuery::default())? {
            for message in self.list_messages(conversation.id)? {
                refs.extend(message.blobs());
            }
        }
        Ok(refs)
    }

    // ---- memory ---------------------------------------------------------

    /// Everything the assistant has been asked to remember, oldest first.
    ///
    /// Order is oldest-first because that is the order they are read into a
    /// prompt, where a later instruction should be the one that wins.
    fn list_memories(&self) -> Result<Vec<Memory>>;

    fn put_memory(&self, memory: &Memory) -> Result<()>;

    fn delete_memory(&self, id: MemoryId) -> Result<()>;

    // ---- skills -----------------------------------------------------------

    /// Every skill, in the order they were created -- the order
    /// `jatayu_assistant::prompt::system_prompt` lists them in, which is what makes the
    /// index read the same way from one turn to the next rather than
    /// reshuffling with whatever order a backend's own storage happens to
    /// return them in.
    fn list_skills(&self) -> Result<Vec<Skill>>;

    fn put_skill(&self, skill: &Skill) -> Result<()>;

    fn delete_skill(&self, id: SkillId) -> Result<()>;

    // ---- memory topics ----------------------------------------------------

    /// Every topic in the tree, by `sort_order` then name. See
    /// [`crate::agent::topics`].
    fn list_memory_topics(&self) -> Result<Vec<MemoryTopic>>;

    fn put_memory_topic(&self, topic: &MemoryTopic) -> Result<()>;

    fn delete_memory_topic(&self, id: MemoryTopicId) -> Result<()>;

    // ---- changes ----------------------------------------------------------

    /// Changes the assistant made on its own, newest first, filtered by
    /// `query`. See [`crate::agent::changes`].
    fn list_changes(&self, query: &ChangeQuery) -> Result<Vec<Change>>;

    fn get_change(&self, id: ChangeId) -> Result<Change>;

    fn put_change(&self, change: &Change) -> Result<()>;

    /// Removes every change made before `before`; returns how many.
    fn purge_changes(&self, before: jiff::Timestamp) -> Result<u64>;
}

/// Associated data for the settings record.
///
/// Constant rather than derived from an id, because there is one of these
/// per vault and it has no id to derive from. It still differs from
/// [`secret_aad`] by more than a word, which is the property that matters:
/// the two singletons cannot be swapped for one another by anybody editing
/// the database, so a stored API key cannot be made to decrypt as a
/// configuration or the reverse.
pub fn settings_aad() -> Vec<u8> {
    b"jatayu.agent-settings.v1".to_vec()
}

pub fn secret_aad() -> Vec<u8> {
    b"jatayu.agent-secret.v1".to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::RoutineRunId;

    #[test]
    fn the_two_singleton_rows_are_sealed_under_different_data() {
        // The property the comments on `settings_aad` claim: swapping one
        // singleton's ciphertext into another's row must fail to open.
        let all = [settings_aad(), secret_aad()];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn a_pinned_chat_is_listed_however_old_and_takes_no_place_from_the_others() {
        let aged = |secs: i64| {
            let mut c = Conversation::new();
            c.updated_at = jiff::Timestamp::from_second(1_800_000_000 - secs).unwrap();
            c
        };
        let (newest, second, third) = (aged(1), aged(2), aged(3));
        let mut pinned = aged(1_000_000);
        pinned.pin = Some(crate::agent::Pin { emoji: "\u{1f3cb}".into(), at: pinned.created_at });
        let rows = vec![third, pinned.clone(), newest.clone(), second.clone()];

        let query = ConversationQuery { with_pinned: true, ..ConversationQuery::chats(2) };
        let ids: Vec<_> = query.apply(rows.clone()).iter().map(|c| c.id).collect();
        assert_eq!(ids, [newest.id, second.id, pinned.id]);
        // Without it a pinned chat is one like any other.
        let ids: Vec<_> = ConversationQuery::chats(2).apply(rows).iter().map(|c| c.id).collect();
        assert_eq!(ids, [newest.id, second.id]);
    }

    #[test]
    fn regular_only_leaves_out_pinned_chats_transcripts_and_the_assistants_own() {
        let q = ConversationQuery { regular_only: true, ..ConversationQuery::default() };
        let chat = Conversation::new();
        assert!(q.matches(&chat));
        let pin = crate::agent::Pin { emoji: "\u{2764}".into(), at: chat.created_at };
        assert!(!q.matches(&Conversation { pin: Some(pin), ..Conversation::new() }));
        assert!(!q.matches(&Conversation { from_assistant: true, ..Conversation::new() }));
        assert!(!q.matches(&Conversation::for_run(RoutineRunId::new(), "Morning brief")));
    }

    #[test]
    fn chats_only_keeps_threads_with_no_run_behind_them() {
        let chat = Conversation::new();
        let brief = Conversation::for_run(RoutineRunId::new(), "Morning brief");
        let q = ConversationQuery::chats(10);
        assert!(q.matches(&chat));
        assert!(!q.matches(&brief));
        assert!(ConversationQuery::recent(10).matches(&brief), "unfiltered keeps everything");
    }

    #[test]
    fn apply_filters_sorts_and_pages_together() {
        // The three used to be split across a store-sql call site that
        // pushed the ordering into SQL and then filtered, offset and capped
        // by hand -- exactly the arithmetic this now does once, so every
        // backend agrees with it rather than reimplementing it.
        let mut old = Conversation::new();
        old.updated_at = jiff::Timestamp::from_second(1_000).unwrap();
        let mut new = Conversation::new();
        new.updated_at = jiff::Timestamp::from_second(2_000).unwrap();
        let brief = Conversation::for_run(RoutineRunId::new(), "Brief");

        let out = ConversationQuery::chats(10).apply(vec![old.clone(), brief, new.clone()]);
        assert_eq!(out.iter().map(|c| c.id).collect::<Vec<_>>(), vec![new.id, old.id]);

        let paged = ConversationQuery {
            limit: Some(1),
            offset: 1,
            chats_only: false,
            ..Default::default()
        }
        .apply(vec![old.clone(), new.clone()]);
        assert_eq!(paged.len(), 1);
        assert_eq!(paged[0].id, old.id, "newest is first, so an offset of one skips it");
    }
}
