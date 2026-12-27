//! The assistant: its configuration, the threads you have had with it, and
//! what you asked it to remember.
//!
//! The sixth domain. Everything here needs an unlocked vault, like every
//! other domain -- which is the whole argument for keeping the model keys in
//! the vault rather than in the platform keychain. A locked vault is a vault
//! whose assistant cannot read your tasks, so a key it could still spend
//! would buy nothing and leak somewhere new. The keys themselves are the
//! models', in [`super::llm`]; what is here are the doors each feature asks
//! through.

use super::Vault;
use crate::agent::{
    AgentSettings, Conversation, MAX_ALL_MEMORIES, MAX_INFERRED, MAX_MEMORIES, MAX_REJECTED,
    Memory, MemoryOrigin, Message, Pin, Skill, skill_library,
};
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::id::{ConversationId, MemoryId, MessageId, SkillId};
use crate::llm::{ModelAccess, ModelTier};
use crate::record::RecordKind;
use crate::store::agent::ConversationQuery;
use crate::timestamped::Timestamped;

/// Oldest-supported first; one nothing has supported, then the oldest written.
fn oldest_supported_first(a: &Memory, b: &Memory) -> std::cmp::Ordering {
    a.last_supported.cmp(&b.last_supported).then_with(|| a.created_at.cmp(&b.created_at))
}

impl Vault {
    /// Does this vault's backend hold conversations at all?
    pub fn supports_agent(&self) -> bool {
        self.with_agent(|_| Ok(())).is_ok()
    }

    pub fn agent_settings(&self) -> Result<AgentSettings> {
        self.with_agent(|a| a.settings())
    }

    // ---- the person's clock ------------------------------------------------

    /// The time zone this person's days are reckoned in: what a record is
    /// stamped with, which day "today" is, where a day's buckets start.
    ///
    /// The zone in the person's assistant settings (`AgentSettings::zone`),
    /// falling back to the machine's when unset. That is the same zone every
    /// assistant turn is told and every tool reckons in, on a personal
    /// installation and on a server holding several people's vaults alike --
    /// the machine's own clock is only the default for someone who has not
    /// chosen another. Never fails: a vault with no assistant support, a
    /// locked vault or a read error all answer the machine's zone. Cached
    /// until the settings change or the vault locks.
    pub fn zone(&self) -> jiff::tz::TimeZone {
        // Never a store read here: this is called from inside other reads,
        // and a read under a held lock waits for itself once a writer
        // queues. The cache is filled when the vault unlocks and whenever the
        // settings are saved; until then, the machine's.
        self.person_clock
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or_else(jiff::tz::TimeZone::system, |c| c.0.clone())
    }

    /// Read the person's zone into the cache [`Vault::zone`] answers from.
    /// Called once the vault has unlocked, outside every lock.
    pub(crate) fn prefill_person_zone(&self) {
        if let Ok(settings) = self.agent_settings() {
            self.keep_person_clock(&settings);
        }
    }

    /// Whether this person reads a twenty-four hour clock
    /// ([`AgentSettings::hour24`]); twelve when nothing has said, or the
    /// settings cannot be read. Cached with the zone, for the same reason.
    pub fn hour24(&self) -> bool {
        self.person_clock.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|c| c.1)
    }

    /// The IANA name of [`Vault::zone`], or `"UTC"` for a zone without one:
    /// what a record's `tz` field is stamped with.
    pub fn zone_name(&self) -> String {
        self.zone().iana_name().unwrap_or("UTC").to_string()
    }

    /// Today, in [`Vault::zone`], by the real clock. A service caller should
    /// prefer `Service::today`, which goes through its injectable clock.
    pub fn today(&self) -> jiff::civil::Date {
        jiff::Timestamp::now().to_zoned(self.zone()).date()
    }

    /// Now, in [`Vault::zone`], by the real clock.
    pub fn now_zoned(&self) -> jiff::Zoned {
        jiff::Timestamp::now().to_zoned(self.zone())
    }

    fn keep_person_clock(&self, settings: &AgentSettings) {
        *self.person_clock.write().unwrap_or_else(|e| e.into_inner()) =
            Some((settings.zone(), settings.hour24 == Some(true)));
    }

    /// Forget the cached zone, so the next [`Vault::zone`] reads the settings
    /// again. Called when the settings are written and when the vault locks.
    pub(crate) fn forget_person_zone(&self) {
        *self.person_clock.write().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Replace the assistant's settings.
    pub fn save_agent_settings(&self, settings: &AgentSettings) -> Result<()> {
        self.writable()?;
        settings.validate()?;
        self.with_agent(|a| a.put_settings(settings))?;
        self.keep_person_clock(settings);
        Ok(())
    }

    /// Read the settings, change them with `change`, and save them, with no
    /// other such change in between -- and answer with what was stored.
    ///
    /// For every write that changes part of the record: the settings pane's
    /// save, a quick ask switched, a website trusted from a question while
    /// the pane is saving. Each reads the whole record and writes it back, so
    /// two at once would each write over what the other added. One lock for
    /// each vault: these are rare and quick, and another person's vault in the
    /// same process has a record of its own.
    pub fn update_agent_settings(
        &self,
        change: impl FnOnce(&mut AgentSettings) -> Result<()>,
    ) -> Result<AgentSettings> {
        let _writing = self
            .edit_locks
            .agent_settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut settings = self.agent_settings()?;
        let before = settings.clone();
        change(&mut settings)?;
        if settings != before {
            self.save_agent_settings(&settings)?;
        }
        self.agent_settings()
    }

    /// Add `site` to the websites the assistant may open without asking --
    /// see [`crate::agent::sites`] -- and answer with the settings as stored.
    /// `site` may be an address or a host; it is stored as the host
    /// [`sites::normalize_site`](crate::agent::sites::normalize_site) names.
    /// Already there (or covered by a site already there) is not an error.
    pub fn trust_site(&self, site: &str) -> Result<AgentSettings> {
        let site = crate::agent::sites::normalize_site(site)?;
        self.update_agent_settings(|settings| {
            if !crate::agent::sites::covers(&settings.safe_sites, &site) {
                settings.safe_sites.push(site);
            }
            Ok(())
        })
    }

    /// Take `site` off the websites the assistant may open without asking,
    /// and answer with the settings as stored. Not there is not an error.
    pub fn untrust_site(&self, site: &str) -> Result<AgentSettings> {
        let site = crate::agent::sites::normalize_site(site)?;
        self.update_agent_settings(|settings| {
            settings.safe_sites.retain(|s| s != &site);
            Ok(())
        })
    }

    /// Let `site` be read in the person's own browser -- see
    /// [`AgentSettings::own_browser_sites`] -- and answer with the settings as
    /// stored. Already there is not an error.
    pub fn allow_own_browser_site(&self, site: &str) -> Result<AgentSettings> {
        let site = crate::agent::sites::normalize_site(site)?;
        self.update_agent_settings(|settings| {
            if !settings.own_browser_sites.contains(&site) {
                settings.own_browser_sites.push(site);
            }
            Ok(())
        })
    }

    /// Ask again before `site` is read in the person's own browser, and
    /// answer with the settings as stored. Not there is not an error.
    pub fn forget_own_browser_site(&self, site: &str) -> Result<AgentSettings> {
        let site = crate::agent::sites::normalize_site(site)?;
        self.update_agent_settings(|settings| {
            settings.own_browser_sites.retain(|s| s != &site);
            Ok(())
        })
    }

    /// Have every voice say `word` as `say` -- see
    /// [`Pronunciation`](crate::speech::Pronunciation) -- and answer with the
    /// settings as stored. A word already there is said the new way.
    pub fn set_pronunciation(&self, word: &str, say: &str) -> Result<AgentSettings> {
        let pronunciation = crate::speech::Pronunciation::new(word, say)?;
        self.update_agent_settings(|settings| {
            let list = &mut settings.pronunciations;
            match list.iter_mut().find(|p| p.is_for(&pronunciation.word)) {
                Some(kept) => *kept = pronunciation,
                None => list.push(pronunciation),
            }
            crate::speech::validate_pronunciations(list)
        })
    }

    /// Let the voices say `word` as they would by themselves again, and
    /// answer with the settings as stored. Not there is not an error.
    pub fn remove_pronunciation(&self, word: &str) -> Result<AgentSettings> {
        self.update_agent_settings(|settings| {
            settings.pronunciations.retain(|p| !p.is_for(word));
            Ok(())
        })
    }

    /// The settings and the model a turn runs on, for the one kind of caller
    /// that needs both: an assistant turn about to be taken.
    ///
    /// `tier` is [`ModelTier::Medium`] for a conversation, a routine or a
    /// dream, and [`ModelTier::Large`] for a research job, which runs on the
    /// medium model when no large one is set. Fails when the assistant is
    /// switched off, before the key is even read.
    pub fn agent_credentials(&self, tier: ModelTier) -> Result<(AgentSettings, ModelAccess)> {
        let settings = self.agent_settings()?;
        if !settings.enabled {
            return Err(Error::Invalid("Assistant is turned off".into()));
        }
        settings.validate()?;
        let model = self.model_access(tier)?;
        Ok((settings, model))
    }

    /// The settings and the model a spoken assistant turn runs on: the
    /// assistant's Voice mode card when set, else its Medium model. Same
    /// switch and validation as [`Vault::agent_credentials`].
    pub fn spoken_agent_credentials(&self) -> Result<(AgentSettings, ModelAccess)> {
        let settings = self.agent_settings()?;
        if !settings.enabled {
            return Err(Error::Invalid("Assistant is turned off".into()));
        }
        settings.validate()?;
        let model = self.voice_mode_access()?;
        Ok((settings, model))
    }

    /// The small model, for a quick ask.
    ///
    /// A separate door because it opens on a different condition: the quick
    /// asks do not consult [`AgentSettings::enabled`], and a person who wants
    /// their shelves filled in but no resident assistant must be able to have
    /// exactly that.
    ///
    /// Takes the ask's name and refuses one the policy has not allowed, so
    /// the check cannot be left to a caller that forgot — this is the only
    /// way a quick ask can get a credential, so it is the right place for the
    /// gate.
    pub fn quick_credentials(&self, name: &str) -> Result<ModelAccess> {
        let settings = self.agent_settings()?;
        if !settings.quick_asks.allows(name) {
            return Err(Error::Invalid(format!("{name} is turned off")));
        }
        self.model_access(ModelTier::Small)
    }

    /// Whether a named quick ask could run right now: the policy allows it,
    /// and the small model is configured and keyed.
    pub fn quick_allows(&self, name: &str) -> bool {
        self.quick_credentials(name).is_ok()
    }

    /// A model for one of mail's own features -- categorising, summarising,
    /// drafting -- with no policy check of its own.
    ///
    /// The third door. `jatayu_service::mail::ai`'s features are gated by
    /// [`crate::mail::mail_ai_allowed`] against the *account* they are about
    /// to touch, not by [`AgentSettings::enabled`] or
    /// [`crate::quick::QuickPolicy`] — mail's own switch, per
    /// `docs/plans/mail.md`'s phase 7. `mailai` calls this after its own gate
    /// has already said yes, rather than being made to satisfy either of the
    /// other two doors' unrelated conditions. Which tier is the feature's
    /// call: sorting is small-model work and a summary is not.
    pub fn mail_ai_credentials(&self, tier: ModelTier) -> Result<ModelAccess> {
        self.model_access(tier)
    }

    // ---- conversations ---------------------------------------------------

    pub fn conversations(&self, query: &ConversationQuery) -> Result<Vec<Conversation>> {
        self.with_agent(|a| a.list_conversations(query))
    }

    pub fn conversation(&self, id: ConversationId) -> Result<Conversation> {
        self.with_agent(|a| a.get_conversation(id))
    }

    pub fn save_conversation(&self, conversation: &Conversation) -> Result<()> {
        self.writable()?;
        self.with_agent(|a| a.put_conversation(conversation))?;
        self.wrote(RecordKind::Conversation, conversation.id);
        Ok(())
    }

    /// Give a conversation the title somebody wrote for it, and hand it back
    /// as stored. When it was last spoken in stays as it was: a thread
    /// renamed is not a thread that moved.
    pub fn rename_conversation(&self, id: ConversationId, title: &str) -> Result<Conversation> {
        let title = Conversation::written_title(title);
        if title.is_empty() {
            return Err(Error::Invalid("a conversation needs a name".into()));
        }
        let _editing = self.editing_conversations();
        let mut conversation = self.conversation(id)?;
        conversation.title = title;
        self.save_conversation(&conversation)?;
        Ok(conversation)
    }

    /// Call a conversation `title`, if it is still called `was`: whether it
    /// was. For a title nobody wrote, which must not replace one somebody did
    /// -- nor the name a chat was pinned under, which they were asked for.
    pub fn name_conversation(&self, id: ConversationId, was: &str, title: &str) -> Result<bool> {
        let _editing = self.editing_conversations();
        let mut conversation = self.conversation(id)?;
        if conversation.title != was || conversation.pin.is_some() {
            return Ok(false);
        }
        conversation.title = title.to_string();
        self.save_conversation(&conversation)?;
        Ok(true)
    }

    /// Keep a chat at hand under `emoji`, called `title`, and hand it back as
    /// stored. One already pinned keeps its place and takes the new name and
    /// emoji. One nothing has been said in yet is saved here, so a subject can
    /// be set up before there is anything to ask about it.
    ///
    /// A chat the assistant began becomes the person's: it writes its next
    /// message in one of its own. The transcript of a routine or a background
    /// job is refused, because it is deleted along with that.
    pub fn pin_conversation(
        &self,
        id: ConversationId,
        title: &str,
        emoji: &str,
    ) -> Result<Conversation> {
        let title = Conversation::written_title(title);
        if title.is_empty() {
            return Err(Error::Invalid("a pinned chat needs a name".into()));
        }
        let emoji = Pin::written_emoji(emoji);
        if emoji.is_empty() {
            return Err(Error::Invalid("a pinned chat needs an emoji".into()));
        }
        let _editing = self.editing_conversations();
        let mut conversation = match self.conversation(id) {
            Ok(conversation) => conversation,
            // One deleted while it was being pinned is not a new one: saved
            // here, it would come back empty under the same id.
            Err(Error::NotFound { .. }) if self.is_deleted_conversation(id) => {
                return Err(Error::Invalid(
                    "this chat was deleted; put it back from Recently deleted to pin it".into(),
                ));
            }
            Err(Error::NotFound { .. }) => Conversation { id, ..Conversation::new() },
            Err(e) => return Err(e),
        };
        if !conversation.is_chat() {
            return Err(Error::Invalid(
                "the record of a routine or a background job cannot be pinned".into(),
            ));
        }
        let at = conversation.pin.map_or_else(jiff::Timestamp::now, |pin| pin.at);
        conversation.title = title;
        conversation.pin = Some(Pin { emoji, at });
        conversation.from_assistant = false;
        self.save_conversation(&conversation)?;
        Ok(conversation)
    }

    /// Put a pinned chat back among the others, with everything said in it.
    pub fn unpin_conversation(&self, id: ConversationId) -> Result<Conversation> {
        let _editing = self.editing_conversations();
        let mut conversation = self.conversation(id)?;
        if conversation.pin.take().is_some() {
            self.save_conversation(&conversation)?;
        }
        Ok(conversation)
    }

    /// Whether a chat is waiting in Recently deleted.
    fn is_deleted_conversation(&self, id: ConversationId) -> bool {
        let record = id.to_string();
        self.trashed().is_ok_and(|kept| {
            kept.iter()
                .any(|t| t.kind == crate::trash::TrashKind::Conversation && t.record_id == record)
        })
    }

    /// The chat the assistant writes to the owner in on `day`, while there is
    /// one and it is still the assistant's: one the owner has pinned is
    /// theirs, and so is one they deleted.
    pub fn assistant_thread(
        &self,
        book: &crate::agent::proactive::AssistantBook,
        day: jiff::civil::Date,
    ) -> Option<ConversationId> {
        book.thread_on(day)
            .filter(|id| self.conversation(*id).is_ok_and(|c| c.from_assistant && c.pin.is_none()))
    }

    /// Held from reading a conversation to writing it back, so that a turn
    /// being saved and somebody renaming its thread do not undo each other.
    fn editing_conversations(&self) -> std::sync::MutexGuard<'_, ()> {
        self.edit_locks.conversations.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Delete a conversation and its messages. Kept in Recently deleted
    /// first, unless it is the transcript of a routine run or a background
    /// job: those are housekeeping that cleans itself up with the run or job,
    /// not something somebody wrote.
    pub fn delete_conversation(&self, id: ConversationId) -> Result<()> {
        self.writable()?;
        self.keep_deleted_conversation(id)?;
        self.remove_conversation(id)
    }

    /// [`Vault::delete_conversation`] for several at once. Answers those that
    /// are gone, in the order asked, one that was not there to begin with
    /// among them. One that fails is left out and does not hold up the rest;
    /// only when nothing could be deleted is why returned.
    pub fn delete_conversations(&self, ids: &[ConversationId]) -> Result<Vec<ConversationId>> {
        self.writable()?;
        let mut seen = std::collections::HashSet::new();
        let mut gone = Vec::with_capacity(ids.len());
        let mut failed = None;
        for &id in ids.iter().filter(|id| seen.insert(**id)) {
            match self.delete_conversation(id) {
                Ok(()) => gone.push(id),
                Err(e) => {
                    tracing::warn!(error = %e, %id, "a chat could not be deleted");
                    failed.get_or_insert(e);
                }
            }
        }
        match failed {
            Some(e) if gone.is_empty() => Err(e),
            _ => Ok(gone),
        }
    }

    /// The delete itself, with no copy kept: what a routine's deletion does to
    /// its runs' transcripts, which are not the person's to get back.
    pub(super) fn remove_conversation(&self, id: ConversationId) -> Result<()> {
        // The messages that held files, named before they go: afterwards
        // there is nothing left to say which they were. Skipped on a
        // backend with no catalog, where it would be a read of the whole
        // thread for nothing.
        let held: Vec<MessageId> = if self.supports_files() {
            self.with_agent(|a| a.list_messages(id))
                .map(|ms| ms.into_iter().filter(|m| !m.files.is_empty()).map(|m| m.id).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        self.with_agent(|a| a.delete_conversation(id))?;
        for message in held {
            self.drop_file_refs(RefOwner::new(RefKind::Message, message));
        }
        self.wrote(RecordKind::Conversation, id);
        Ok(())
    }

    /// Keep a conversation and its messages in Recently deleted, ahead of the
    /// delete. A thread that is not there keeps nothing, and one that is a
    /// run's or a job's transcript is not kept.
    fn keep_deleted_conversation(&self, id: ConversationId) -> Result<()> {
        use crate::trash::{Trashed, agent::TrashedConversation};
        let Ok(conversation) = self.conversation(id) else { return Ok(()) };
        if conversation.run_id.is_some() || conversation.job_id.is_some() {
            return Ok(());
        }
        let messages = self.messages(id)?;
        let title = if conversation.title.trim().is_empty() {
            super::trash::untitled(crate::trash::TrashKind::Conversation)
        } else {
            conversation.title.clone()
        };
        let detail = match messages.len() {
            0 => None,
            1 => Some("with 1 message".to_string()),
            n => Some(format!("with {n} messages")),
        };
        self.keep_deleted(
            id.to_string(),
            title,
            detail,
            Trashed::Conversation(TrashedConversation { conversation, messages }),
        )?;
        Ok(())
    }

    pub fn messages(&self, id: ConversationId) -> Result<Vec<Message>> {
        self.with_agent(|a| a.list_messages(id))
    }

    pub fn message_count(&self, id: ConversationId) -> Result<u64> {
        self.with_agent(|a| a.count_messages(id))
    }

    /// Write a turn, and touch the thread it belongs to.
    ///
    /// The two go together because they are never wanted apart: a message
    /// that did not move its conversation to the top of the history list is
    /// a message somebody will fail to find again. The thread is also named
    /// here, from the first thing the person typed ([`Conversation::title_of`]),
    /// until the small model or the person gives it a better name.
    ///
    /// A failure to update the conversation is not allowed to lose the
    /// message: the touch is best-effort. See [`Vault::save_messages`].
    pub fn save_message(&self, message: &Message) -> Result<()> {
        self.save_messages(std::slice::from_ref(message))
    }

    /// [`Vault::save_message`] for several messages of one conversation at
    /// once -- a reply and the results of the tools it ran -- written with
    /// the one touch of their thread they come to, in one commit rather than
    /// two for each.
    ///
    /// The thread is read first and touched as each message in turn would
    /// have touched it. Should it fail to read, or the write with it fail,
    /// the messages are written without it: a failed touch never loses a
    /// message.
    pub fn save_messages(&self, messages: &[Message]) -> Result<()> {
        self.writable()?;
        let Some(first) = messages.first() else { return Ok(()) };
        let thread = first.conversation_id;
        debug_assert!(messages.iter().all(|m| m.conversation_id == thread), "one thread at a time");
        let _editing = self.editing_conversations();
        let touched = match self.conversation(thread) {
            Ok(mut conversation) => {
                for message in messages.iter().filter(|m| m.conversation_id == thread) {
                    touch(&mut conversation, message);
                }
                Some(conversation)
            }
            Err(e) => {
                tracing::warn!(error = %e, "writing messages without touching their conversation");
                None
            }
        };
        let mut touched_it = touched.is_some();
        if let Err(e) = self.with_agent(|a| a.put_messages_touching(messages, touched.as_ref())) {
            if touched.is_none() {
                return Err(e);
            }
            tracing::warn!(error = %e, "writing messages without touching their conversation");
            touched_it = false;
            self.with_agent(|a| a.put_messages_touching(messages, None))?;
        }
        for message in messages {
            self.track_file_refs(
                RefOwner::new(RefKind::Message, message.id),
                message.files.iter().copied(),
            );
            self.wrote(RecordKind::Message, message.id);
        }
        if touched_it {
            self.wrote(RecordKind::Conversation, thread);
        }
        Ok(())
    }

    pub fn delete_message(&self, id: MessageId) -> Result<()> {
        self.writable()?;
        self.with_agent(|a| a.delete_message(id))?;
        self.drop_file_refs(RefOwner::new(RefKind::Message, id));
        self.wrote(RecordKind::Message, id);
        Ok(())
    }

    // ---- memory ----------------------------------------------------------

    pub fn memories(&self) -> Result<Vec<Memory>> {
        self.with_agent(|a| a.list_memories())
    }

    /// Write a memory, trimming its group if the ceiling has been reached.
    ///
    /// The trim happens here rather than being left to the assistant because
    /// an agent asked to tidy up after itself does not. What a prompt carries
    /// is what is kept small: instructions, the inbox (memories not filed
    /// under a topic) and the topics' summaries. So the three caps below
    /// count only the memories read into every prompt
    /// ([`Memory::in_every_prompt`]); a filed memory costs a prompt nothing
    /// and counts only toward [`MAX_ALL_MEMORIES`], a bound on storage.
    /// Pinned memories -- the ones a person wrote or edited by hand -- are
    /// never the ones dropped, and the memory just written is never the one
    /// dropped either, which is what would otherwise happen at a ceiling of
    /// one.
    ///
    /// Told and confirmed memories are one group, capped at [`MAX_MEMORIES`]
    /// and evicted oldest-written first. Inferred memories are a second
    /// group, capped at [`MAX_INFERRED`] and evicted oldest-*supported* first
    /// -- a `None` counts as the oldest, and ties are broken by when it was
    /// written -- because the one yesterday's data confirmed is the one worth
    /// keeping. Rejected memories, filed or not, are a third group, capped at
    /// [`MAX_REJECTED`] and evicted oldest-written first, so the "do not
    /// assume" list stays a fixed size without forgetting a rejection the
    /// moment a newer one arrives. Past [`MAX_ALL_MEMORIES`] in all, the
    /// oldest-supported filed memories nothing protects go.
    ///
    /// A write makes room for itself and no more: one memory goes from a
    /// group this one joined, and none from a group it was already in. A
    /// group can be far over its cap without a write -- removing a topic
    /// leaves everything in it unfiled at once -- and trimming it to the cap
    /// then would delete a topic's worth of what somebody said. The prompt
    /// reads only the newest of a group anyway, and a dream files the rest.
    ///
    /// Returns every memory evicted, so a caller can say what it forgot.
    pub fn save_memory(&self, memory: &Memory) -> Result<Vec<Memory>> {
        self.writable()?;
        memory.validate()?;
        let before = self.memories()?.into_iter().find(|m| m.id == memory.id);
        self.with_agent(|a| a.put_memory(memory))?;
        self.wrote(RecordKind::Memory, memory.id);
        let joined =
            |group: fn(&Memory) -> bool| group(memory) && !before.as_ref().is_some_and(group);

        let existing = self.memories()?;

        // Oldest-written first, which is the order `memories()` already
        // returns -- filtering preserves it.
        let mut evicted = Vec::new();
        let told: fn(&Memory) -> bool = |m| {
            m.in_every_prompt() && matches!(m.origin, MemoryOrigin::Told | MemoryOrigin::Confirmed)
        };
        if joined(told) {
            let group = existing.iter().filter(|m| told(m)).cloned().collect();
            evicted.extend(self.evict_one_over_cap(group, MAX_MEMORIES, memory.id)?);
        }

        // Oldest-*supported* first, not oldest-written. `None` sorts before
        // any `Some`, which is exactly "a memory nothing has confirmed yet
        // counts as the oldest".
        let inferred: fn(&Memory) -> bool =
            |m| m.in_every_prompt() && m.origin == MemoryOrigin::Inferred;
        if joined(inferred) {
            let mut group: Vec<Memory> = existing.iter().filter(|m| inferred(m)).cloned().collect();
            group.sort_by(oldest_supported_first);
            evicted.extend(self.evict_one_over_cap(group, MAX_INFERRED, memory.id)?);
        }

        let rejected: fn(&Memory) -> bool = |m| m.origin == MemoryOrigin::Rejected;
        if joined(rejected) {
            let group = existing.iter().filter(|m| rejected(m)).cloned().collect();
            evicted.extend(self.evict_one_over_cap(group, MAX_REJECTED, memory.id)?);
        }

        // The bound on storage: only filed memories are let go for it.
        let left = existing.len() - evicted.len();
        if before.is_none() && left > MAX_ALL_MEMORIES {
            let mut filed: Vec<Memory> = existing
                .iter()
                .filter(|m| {
                    !m.in_every_prompt()
                        && !m.protected()
                        && m.origin != MemoryOrigin::Rejected
                        && !evicted.iter().any(|e| e.id == m.id)
                })
                .cloned()
                .collect();
            filed.sort_by(oldest_supported_first);
            let cap = filed.len().saturating_sub(left - MAX_ALL_MEMORIES);
            evicted.extend(self.evict_one_over_cap(filed, cap, memory.id)?);
        }

        Ok(evicted)
    }

    /// Delete the first of `group` when it is over `cap` -- the oldest, as
    /// `group` is already ordered -- skipping anything pinned and `keep`.
    /// Shared by the groups [`Vault::save_memory`] trims: each passes its own
    /// notion of "oldest first" in.
    fn evict_one_over_cap(
        &self,
        group: Vec<Memory>,
        cap: usize,
        keep: MemoryId,
    ) -> Result<Option<Memory>> {
        if group.len() <= cap {
            return Ok(None);
        }
        let Some(m) = group.into_iter().find(|m| !m.pinned && m.id != keep) else {
            return Ok(None);
        };
        self.with_agent(|a| a.delete_memory(m.id))?;
        self.wrote(RecordKind::Memory, m.id);
        Ok(Some(m))
    }

    /// Change who stands behind a memory: confirm an inferred one, agree
    /// with it, strike it out, or put a confirmed one back to a plain told
    /// fact. Stamps `updated_at` and saves through [`Vault::save_memory`] so
    /// the usual caps apply, and returns the memory as saved.
    ///
    /// `Inferred` is refused whatever the memory's current origin: only a
    /// dream infers, and a hand-set "inferred" fact would be an instruction
    /// wearing the one heading that tells the model it might be wrong.
    /// `Told` is only accepted coming from `Confirmed` or `Told` itself,
    /// because a memory that was actually inferred or already struck out
    /// has no "back to told" -- the dream never told it anything, and
    /// letting a rejection quietly become a standing instruction would
    /// defeat the point of rejecting it.
    pub fn set_memory_origin(&self, id: MemoryId, origin: MemoryOrigin) -> Result<Memory> {
        self.writable()?;
        let mut memory = self
            .memories()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| Error::NotFound { kind: "memory", id: id.to_string() })?;

        match origin {
            MemoryOrigin::Inferred => {
                return Err(Error::Invalid(
                    "a memory’s origin can’t be set to inferred by hand; only the nightly review does that"
                        .into(),
                ));
            }
            MemoryOrigin::Told
                if !matches!(memory.origin, MemoryOrigin::Confirmed | MemoryOrigin::Told) =>
            {
                return Err(Error::Invalid(
                    "a memory can only be set back to told from confirmed or told".into(),
                ));
            }
            MemoryOrigin::Told | MemoryOrigin::Confirmed | MemoryOrigin::Rejected => {}
        }

        memory.origin = origin;
        memory.touch();
        self.save_memory(&memory)?;
        Ok(memory)
    }

    /// Delete a memory, keeping it in Recently deleted first. The assistant's
    /// own housekeeping (trimming a group to its ceiling) does not come through
    /// here and keeps nothing.
    pub fn delete_memory(&self, id: MemoryId) -> Result<()> {
        self.writable()?;
        if let Some(memory) = self.memories()?.into_iter().find(|m| m.id == id) {
            let title = Conversation::title_from(&memory.text);
            let title = if title.is_empty() {
                super::trash::untitled(crate::trash::TrashKind::Memory)
            } else {
                title
            };
            self.keep_deleted(
                id.to_string(),
                title,
                None,
                crate::trash::Trashed::Memory(crate::trash::agent::TrashedMemory { memory }),
            )?;
        }
        self.with_agent(|a| a.delete_memory(id))?;
        self.wrote(RecordKind::Memory, id);
        Ok(())
    }

    // ---- skills -----------------------------------------------------------

    /// Every skill there is to use: the ones saved in this vault, and the
    /// ready-made ones that ship with the app. See
    /// [`skill_library`](crate::agent::skill_library).
    pub fn skills(&self) -> Result<Vec<Skill>> {
        self.saved_skills().map(skill_library::with_ready_made)
    }

    /// Only the skills this vault holds a record of: the person's own, and
    /// the ready-made ones they switched off or edited.
    pub fn saved_skills(&self) -> Result<Vec<Skill>> {
        self.with_agent(|a| a.list_skills())
    }

    pub fn save_skill(&self, skill: &Skill) -> Result<()> {
        self.writable()?;
        skill.validate()?;
        let skill = skill_library::to_save(skill);
        self.with_agent(|a| a.put_skill(&skill))?;
        self.wrote(RecordKind::Skill, skill.id);
        Ok(())
    }

    /// Delete a skill, keeping it in Recently deleted first. A ready-made one
    /// is refused: it can only be switched off.
    pub fn delete_skill(&self, id: SkillId) -> Result<()> {
        self.writable()?;
        if let Some(skill) = self.skills()?.into_iter().find(|s| s.id == id) {
            skill_library::refuse_deleting(&skill)?;
            let title = if skill.name.trim().is_empty() {
                super::trash::untitled(crate::trash::TrashKind::Skill)
            } else {
                skill.name.clone()
            };
            self.keep_deleted(
                id.to_string(),
                title,
                None,
                crate::trash::Trashed::Skill(crate::trash::agent::TrashedSkill { skill }),
            )?;
        }
        self.with_agent(|a| a.delete_skill(id))?;
        self.wrote(RecordKind::Skill, id);
        Ok(())
    }
}

/// Move `conversation` on for `message`, as writing it does: to the top of
/// the history list, and named from the first thing the person said if it
/// has no name yet.
fn touch(conversation: &mut Conversation, message: &Message) {
    conversation.updated_at = message.created_at.max(conversation.updated_at);
    if conversation.title.is_empty() && message.role == crate::agent::Role::User {
        conversation.title = Conversation::title_of(message);
    }
}
