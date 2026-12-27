import type {
  AgentSettings,
  AssistantDay,
  ChangeId,
  ChangeQuery,
  ConversationId,
  GrowthSettings,
  GrowthView,
  Learnable,
  LearnedView,
  LessonId,
  MailAgentOriginKind,
  Memory,
  MemoryId,
  MemoryOrigin,
  MemoryTopic,
  MemoryTopicId,
  TalkStats,
  Voice,
} from '../types'
import { call } from './transport'

export const assistantApi = {
  /** Confirm an inferred memory, or strike it out as rejected. */
  setMemoryOrigin: (id: MemoryId, origin: MemoryOrigin) => call('setMemoryOrigin', { id, origin }),

  // ── What Jatayu has learned ────────────────────────────────────────
  //
  // See docs/plans/learned-prompts.md. Everything that changes a prompt's
  // section answers that prompt as it is now.

  /** Every prompt that learns, in the order the page shows them. */
  learned: (): Promise<LearnedView[]> => call('learned', {}),
  switchLearning: (prompt: Learnable, on: boolean) => call('switchLearning', { prompt, on }),
  /** A line of their own: a new one without an `id`, else that one changed. */
  saveOwnLine: (prompt: Learnable, text: string, id?: LessonId) =>
    call('saveOwnLine', { prompt, id, text }),
  removeOwnLine: (prompt: Learnable, id: LessonId) => call('removeOwnLine', { prompt, id }),
  /** A learned line put in their words, which makes it theirs. */
  changeLesson: (prompt: Learnable, id: LessonId, text: string) =>
    call('changeLesson', { prompt, id, text }),
  strikeLesson: (prompt: Learnable, id: LessonId) => call('strikeLesson', { prompt, id }),
  unstrikeLesson: (prompt: Learnable, id: LessonId) => call('unstrikeLesson', { prompt, id }),
  /** An earlier change undone: the whole of it, or the one at `change`. */
  undoLesson: (prompt: Learnable, version: number, change?: number) =>
    call('undoLesson', { prompt, version, change }),
  forgetLearned: (prompt: Learnable) => call('forgetLearned', { prompt }),
  /** A pass now. Several seconds. */
  learnNow: (prompt: Learnable) => call('learnNow', { prompt }),

  // ── The assistant ──────────────────────────────────────────────────
  //
  // Available only when `status.capabilities.agent` is true. Small, because
  // almost everything the assistant can do it does through its *tools*,
  // which live in the Rust core and never cross this boundary. What is here
  // is configuring it, reading its threads back, and the two halves of one
  // exchange: `sendMessage` (exported separately, because it streams) and
  // the confirmation that answers it.

  /** Whether the computer holding the vault has a browser the assistant can
   *  drive. */
  browserFound: (): Promise<boolean> => call('browserFound', {}),
  /** Returns what was actually stored. */
  saveAgentSettings: (settings: AgentSettings) => call('saveAgentSettings', { settings }),
  // The assistant's day -- see `jatayu_core::agent::proactive` and
  // docs/plans/behaviour-change.md. Its switches are `AgentSettings` fields.
  assistantDay: (): Promise<AssistantDay> => call('assistantDay', {}),
  /** Queue a daytime run of the nightly dream now. */
  thinkNow: (): Promise<void> => call('thinkNow', {}),
  // Feedback -- see `jatayu_core::agent::growth` and docs/plans/growth.md.
  // How often and where are `AgentSettings.growth`, saved with the settings.
  growth: (): Promise<GrowthView> => call('growth', {}),
  /** Its own save: a whole settings save keeps what is stored for feedback. */
  saveGrowthSettings: (settings: GrowthSettings): Promise<AgentSettings> =>
    call('saveGrowthSettings', { settings }),
  /** The person's part in the meeting whose words are in `noteId`; null when it cannot tell. */
  meetingVoices: (noteId: string): Promise<Voice[]> => call('meetingVoices', { noteId }),
  talkStats: (noteId: string): Promise<TalkStats | null> => call('talkStats', { noteId }),
  /** How you spoke in the meeting whose words are in `noteId`. */
  meetingSpeaking: (noteId: string) => call('meetingSpeaking', { noteId }),
  /** The note a transcript is under; null once it is gone. */
  transcriptNote: (id: string) => call('transcriptNote', { id }),
  /** Keep a meeting out of every chart, tracker and experiment, or let it back. */
  leaveMeetingOut: (noteId: string, out: boolean) => call('leaveMeetingOut', { noteId, out }),
  /** Score how well you put it in one meeting, now. */
  scoreEloquence: (noteId: string) => call('scoreEloquence', { noteId }),
  /** Score the check's meetings twice each, in the background. */
  startEloquenceCheck: () => call('startEloquenceCheck', {}),
  /** Your own mark, 1 to 10; null takes it back. */
  rateEloquence: (noteId: string, rating: number | null) =>
    call('rateEloquence', { noteId, rating }),

  /** The newest chats, and every pinned one after them whatever the limit. */
  conversations: (limit?: number) => call('listConversations', { limit }),

  /**
   * Keep a chat at hand under an emoji and a name, or give a pinned one new
   * ones. Saves a chat nothing has been said in yet.
   */
  pinConversation: (id: ConversationId, title: string, emoji: string) =>
    call('pinConversation', { id, title, emoji }),

  unpinConversation: (id: ConversationId) => call('unpinConversation', { id }),

  /** Delete several chats, each into Recently deleted. Answers the ones that
   *  are gone: one that could not be deleted is not among them. */
  deleteConversations: (ids: ConversationId[]) => call('deleteConversations', { ids }),

  /** Mints an unsaved thread; the first message is what saves it. */
  newConversation: () => call('newConversation', {}),

  /**
   * Answer a confirmation the assistant is waiting on. False means nothing
   * was waiting any more -- a turn cancelled between the question and the
   * click -- which the panel treats as a dismissal rather than an error.
   *
   * `later` parks the call as a proposal instead of running or refusing it;
   * `approved` keeps its old meaning either way, for a card that never
   * offered "later" at all. See `docs/plans/dreaming.md`'s Phase 5.
   *
   * `always` (with `approved`) is "yes, and open pages on this question's
   * website without asking from now on" -- the site is the one the question
   * named, so it is added by the backend, not sent from here.
   */
  confirmToolCall: (callId: string, approved: boolean, later = false, always = false) =>
    call('confirmToolCall', { callId, approved, later, always }),

  /**
   * Let the assistant open pages on a website without asking. `site` may be
   * an address or a host; the backend keeps it as a host (lower-case, no
   * `www.`, scheme or path) and refuses what is not one -- its message is
   * for showing. Answers with the settings as stored.
   */
  trustSite: (site: string) => call('trustSite', { site }),

  /** Take a website off the safe ones. Answers with the settings as stored. */
  untrustSite: (site: string) => call('untrustSite', { site }),

  /**
   * Let Jatayu read `site`, and no name under it, in the person's own browser
   * when it won't open any other way. Kept and refused as `trustSite`'s is.
   */
  allowOwnBrowserSite: (site: string) => call('allowOwnBrowserSite', { site }),

  /** Ask again before `site` is read there. */
  forgetOwnBrowserSite: (site: string) => call('forgetOwnBrowserSite', { site }),

  /**
   * Have every voice say `word` as `say` (plain letters, syllables split by
   * hyphens, the stressed one in capitals). A word already there is said the
   * new way. The backend's refusal is for showing. Answers with the settings
   * as stored.
   */
  setPronunciation: (word: string, say: string) => call('setPronunciation', { word, say }),

  /** Let the voices say `word` their own way again. Answers with the settings as stored. */
  removePronunciation: (word: string) => call('removePronunciation', { word }),

  /**
   * Stop the turn running in a thread. What it had said and done so far is
   * kept; a question it was waiting on is withdrawn, as though declined.
   * False means nothing was running -- it finished on its own between the
   * press and the request -- which is not worth telling anybody about.
   */
  cancelTurn: (conversationId: ConversationId) => call('cancelTurn', { conversationId }),

  memories: () => call('listMemories', {}),

  /** A blank memory with an id, pinned. The core allocates it. */
  newMemory: () => call('newMemory', {}),

  /**
   * Saving by hand also pins: a fact somebody typed is not one the
   * assistant's own housekeeping may drop. Returns what it evicted.
   */
  saveMemory: (memory: Memory) => call('saveMemory', { memory }),

  /** The topics memories are filed under; a tree by `parentId`. */
  memoryTopics: () => call('listMemoryTopics', {}),
  /** A summary rewritten here comes back pinned: the owner's words win. */
  saveMemoryTopic: (topic: MemoryTopic) => call('saveMemoryTopic', { topic }),
  /** Its memories and subtopics move to `into`, or to its parent (the inbox, at the top). */
  deleteMemoryTopic: (id: MemoryTopicId, into: MemoryTopicId | null = null) =>
    call('deleteMemoryTopic', { id, into }),
  /** File one memory under a topic; `null` puts it back in the inbox. */
  fileMemory: (id: MemoryId, topicId: MemoryTopicId | null) => call('fileMemory', { id, topicId }),

  /** What the assistant changed on its own, newest first. */
  assistantChanges: (query: ChangeQuery = {}) => call('listChanges', { query }),
  /** Put one back. Refused when something it touched has changed since. */
  undoChange: (id: ChangeId) => call('undoChange', { id }),

  skills: () => call('listSkills', {}),

  /** The skills that ship with the app, each marked with whether it was added and left alone. */
  skillLibrary: () => call('skillLibrary', {}),

  /** Add a shipped skill, or put back its original text over the person's skill of that name. */
  addLibrarySkill: (slug: string) => call('addLibrarySkill', { slug }),

  /** A blank skill with an id, switched on. The core allocates it. */
  newSkill: () => call('newSkill', {}),

  /**
   * What one kind of agent has done with mail -- newest first, resolved
   * into an address and a subject rather than the bare ids `Op` itself
   * carries. What Settings → Activity draws for each connected MCP client,
   * and the assistant's own settings draw for itself. `cursor` is the
   * previous page's own last `opId`; omit it for the first page.
   */
  mailActionsByOrigin: (kind: MailAgentOriginKind, limit?: number, cursor?: string | null) =>
    call('mailActionsByOrigin', { kind, limit: limit ?? null, cursor: cursor ?? null }),
}
