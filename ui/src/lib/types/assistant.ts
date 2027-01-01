import type { Push } from './assistant-day'
import type { EventDraft, EventScope, Recurrence } from './calendar'
import type { ContentRef } from './feed'
import type { FileId } from './files'
import type { GrowthSettings } from './growth'
import type {
  BlobId,
  CalendarId,
  ChangeId,
  ConversationId,
  EventId,
  JobId,
  JournalId,
  MemoryId,
  MemoryTopicId,
  MessageId,
  RoutineRunId,
  SkillId,
  TaskId,
  TrackerId,
} from './ids'
import type { Attachment, Note } from './journal'
import type { ThreadId } from './mail'
import type { ProposalPolicy } from './proposals'
import type { Goal, Purpose } from './purpose'
import type { FilingSettings, Priority, ReminderSettings, Task, TimeBlock } from './tasks'
import type { TrackerKind } from './tracking'

// ── The assistant ────────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::agent`. Which model it runs on is the models'
// business, above.

/**
 * Which quick asks may run, as the difference from the defaults.
 *
 * Stored this way rather than as a list of what is on so that an ask added in
 * a later build arrives at its own default, instead of arriving switched off
 * because a settings record written last year did not mention it.
 */
export interface QuickPolicy {
  allowed?: string[]
  denied?: string[]
}

/**
 * What young Jatayu, the bird beside the assistant, looks like: one word from
 * the list in `companion.ts`. One this build does not know, or one left out,
 * is drawn as the default. Mirrors `jatayu_core::agent::Companion`.
 */
export interface Companion {
  plumage?: string
}

/**
 * How every voice says one word or name -- in a conversation, mail read aloud
 * and Listen. Mirrors `jatayu_core::speech::Pronunciation`.
 */
export interface Pronunciation {
  /** The word as written: found whole, whatever its case. */
  word: string
  /**
   * How it sounds, in plain letters: syllables split by hyphens, the stressed
   * one in capitals ("shiv-AWN").
   */
  say: string
}

/** What the assistant can do at the computer a window is on, as its shell
 *  reports it (`desk_abilities`). Opening links and timers every desk does. */
export interface DeskAbilities {
  apps: boolean
  files: boolean
  sections: boolean
  media: boolean
  volume: boolean
  /** The desktop's own switches that can be flipped there. */
  settings: ('do_not_disturb' | 'dark_mode' | 'night_light')[]
  lock: boolean
  copy: boolean
  see: boolean
  act: boolean
  /** Whether this computer can go to places by name. */
  go: boolean
  /** Which system this computer runs, where its shell says. */
  system: string | null
}

export interface AgentSettings {
  /** Off until somebody turns it on, and off in a new vault. */
  enabled: boolean
  /**
   * What to call it. Empty means unnamed, and an unnamed assistant is "the
   * assistant" in the rail's header and in its own system prompt.
   */
  name: string
  /**
   * The bird in the header, or `null` for none. A record from before there
   * was one arrives as `{}`, the default bird. Optional only because a
   * backend older than the field leaves it out, which reads the same way.
   */
  companion?: Companion | null
  /** Which quick asks are allowed, by name. */
  quickAsks: QuickPolicy
  /** The person's own standing instructions. */
  instructions: string
  /**
   * Whether the times written out in reminders, notifications and the brief run
   * to twenty-four hours. Absent until a window has said, and reads as twelve.
   */
  hour24?: boolean | null
  /** Whether a destructive tool call stops and asks first. */
  confirmDestructive: boolean
  /**
   * Whether a search or a page open that could carry something out stops and
   * asks first. On unless turned off. Optional only because a backend older
   * than the field leaves it out, which reads as on — those turns asked.
   * A routine or a background job still stops either way.
   */
  confirmWeb?: boolean
  /**
   * Websites the assistant may open without asking -- hosts such as
   * `wikipedia.org`, each covering the names under it and every address on
   * them. Changed only with
   * `trustSite` / `untrustSite`: `saveAgentSettings` keeps whatever is stored.
   * Absent when empty.
   */
  safeSites?: string[]
  /**
   * Websites Jatayu may read in the person's own browser, where they may be
   * signed in, when a page won't open any other way. Each is one host and no
   * name under it. Changed only with `allowOwnBrowserSite` /
   * `forgetOwnBrowserSite`, and by a yes to the question. Absent when empty.
   */
  ownBrowserSites?: string[]
  /**
   * How the voices say words they would otherwise say wrong. Changed only
   * with `setPronunciation` / `removePronunciation` (and by the assistant's
   * `remember_pronunciation`): `saveAgentSettings` keeps whatever is stored.
   * Absent when empty.
   */
  pronunciations?: Pronunciation[]
  /** Model turns one request may take before the loop gives up. */
  maxSteps: number
  /** Whether the assistant may write memories. */
  remember: boolean
  /**
   * The person's own IANA time zone. `null` means this machine's.
   *
   * Here rather than read from the host because the host may not be where the
   * person is: a vault served from a machine under a desk has that machine's
   * clock, and a routine set for seven in the morning has to mean seven where
   * the person is.
   */
  timezone?: string | null
  /**
   * Whether the assistant may search the web.
   *
   * Off until somebody says otherwise. It is the one thing it does that leaves
   * this computer for somewhere the person did not choose: everything else
   * happens between here and the model endpoint they configured.
   */
  web: boolean
  /**
   * Whether the assistant may drive a browser: a private, throwaway copy of
   * the Chrome or Chromium on this computer, to click and fill in forms. Only
   * with `web` on, and off until turned on. Typing into a page always asks.
   * Optional because a backend older than the field leaves it out.
   */
  browser?: boolean
  /**
   * Whether the assistant dreams: reads the day overnight, revises what it
   * has noticed about the person, and leaves proposals. Off by default,
   * because it reads the journal. Turning it on creates the three dream
   * routines; turning it off disables them.
   */
  dreaming?: boolean
  /** The global switch over every journal's `assistantLearns`. Default on;
   *  off means no journal is read while dreaming, whatever each one says. */
  learnFromJournals?: boolean
  /** The steps of a session that is saved or started are described, and a video
   *  of each is looked for, with nobody asking. Default on. */
  stepHelp?: boolean
  /** Which kinds of record the assistant may propose. */
  proposals?: ProposalPolicy
  /** Filing new tasks, projects and goals. Absent while it is the default: all on. */
  filing?: FilingSettings
  /**
   * Whether a scheduled routine, finding nobody there to confirm a delete or
   * a send, leaves a proposal instead of giving up on the spot. Off by
   * default -- a routine that leaves deletions waiting is a different
   * promise from one that refuses them.
   */
  parkUnattended?: boolean
  /** Where reminders go. Absent is the default: yours on the desktop, the assistant's in the chat. */
  reminders?: ReminderSettings
  /**
   * The person's night. Updates from background work are not spoken in a voice
   * session in it (they still go to the chat and the thread); the assistant
   * never calls in it, and sends nothing of its own unless they have been up in
   * the last twenty minutes. Absent is off -- and off, the assistant still
   * treats 22:00 to 07:00 as their night when it would reach them.
   */
  quietHours?: QuietHours
  /**
   * Whether the assistant may act on this computer when somebody is at it:
   * open links, apps and files, search a website in the browser, control
   * what is playing and the volume, switch Do Not Disturb, dark mode and
   * Night Light, lock the screen, copy, and set timers. Never from a chat, a
   * routine or a job. Absent is off.
   */
  desktop?: boolean
  /**
   * Whether the assistant may take a picture of this computer's screen and
   * send it to the model when asked about what is on it. The picture is not
   * kept. Only while `desktop` is on. Absent is off.
   */
  seeScreen?: boolean
  /**
   * Whether the assistant may use the mouse and keyboard in the person's
   * apps. Only while `desktop` and `seeScreen` are on. Absent is off.
   */
  useComputer?: boolean
  /**
   * Websites somebody added to search by name, besides the built-in ones
   * (Google, Amazon, YouTube...). One with a built-in site's name replaces
   * it. Absent is none.
   */
  searchSites?: SearchSite[]
  /**
   * Whether the assistant may reach them on its own while it is proactive
   * (dreaming on): a card on the desktop, the phone, a word in a voice session,
   * a call. Off, it still plans and decides, and keeps what it would have sent
   * as held. Absent is off.
   */
  reachOut?: boolean
  /** Whether it may call their phone, never in their night. Absent is off. */
  calls?: boolean
  /** How hard it pushes. Absent is steady. */
  push?: Push
  /** The most times a day it reaches them on its own, besides the day's two conversations. Absent is 8. */
  maxContacts?: number
  /** The most times a day it stops to think a change in the day through (the nightly dream not counted). Absent is 3. */
  maxDeep?: number
  /** The most quick looks a day. Absent is 48. */
  maxChecks?: number
  /** Feedback: how often it may come and where it may look. Absent is the defaults. */
  growth?: GrowthSettings
}

/** A website searched by putting the words into its address, where `{query}` is. */
export interface SearchSite {
  /** What somebody calls it: "Amazon", "the wiki". */
  name: string
  /** The results page's address, with `{query}` where the words go. */
  url: string
}

/** The hours in which updates are not spoken: local times as `HH:MM`, wrapping midnight. */
export interface QuietHours {
  enabled: boolean
  start: string
  end: string
}

// ── What is on screen, for the assistant ─────────────────────────────────
//
// `jatayu_assistant::onscreen`, in Rust. References, not prose: the service looks
// each one up and describes it through the same mail gate the assistant's
// tools use -- see that module's docs, and `lib/shell/onscreen.ts` for the
// interface's half.

/** Which app is open -- every `Section`, plus Settings standing in for one. */
export const ON_SCREEN_APPS = [
  'overview',
  'notes',
  'todo',
  'calendar',
  'library',
  'mail',
  'feed',
  'money',
  'screentime',
  'files',
  'health',
  'practice',
  'assistant',
  'journal',
  'settings',
] as const
export type OnScreenApp = (typeof ON_SCREEN_APPS)[number]

/** Every kind of record the interface can say is on screen. `shelf` is the
 *  library's `Kind`; `message` is a piece of mail, not a chat message. */
export const SHOWN_KINDS = [
  'journal',
  'entry',
  'note',
  'project',
  'task',
  'block',
  'area',
  'goal',
  'calendar',
  'event',
  'shelf',
  'item',
  'tracker',
  'account',
  'mailbox',
  'thread',
  'message',
  'draft',
  'newsSource',
  'story',
  'bankAccount',
  'txn',
  'file',
  'album',
  'medication',
  'condition',
  'healthDocument',
  'labResult',
  'workout',
  'meal',
  'bodyCheckin',
  'healthEntry',
] as const
export type ShownKind = (typeof SHOWN_KINDS)[number]

/** One record on screen. */
export interface Shown {
  kind: ShownKind
  id: string
}

/** What `send_message` carries about the screen. */
export interface OnScreen {
  app: OnScreenApp
  /** The interface's own words for where in the app -- never a record's
   *  name, which travels as a reference in `within` instead. */
  view?: string | null
  /** What narrows the list: the mailbox, the project, the shelf. */
  within?: Shown[]
  /** What is open, most specific first. */
  open?: Shown[]
  /** What they typed into the search bar. */
  query?: string | null
  /** The document open in the reader, and where in it they are. */
  reader?: ReaderAt | null
  /** What the player or Listen has loaded, and where in it. */
  playing?: PlayingAt | null
}

/** What is being heard or watched, by reference and position only. */
export interface PlayingAt {
  what: ContentRef
  /** The player's position; absent for an article read aloud. */
  positionMs?: number | null
  durationMs?: number | null
  paused: boolean
}

/** Where in a document somebody is reading -- by file, page and block, never
 *  by a heading's or a passage's words. See `onscreen.rs`' `ReaderAt`. */
export interface ReaderAt {
  file: FileId
  /** The page at the top of the reader, from 1. */
  page: number
  /** The last page at least partly in view, when it is not `page`. */
  lastPage?: number | null
  /** The first block in view (anything but a PDF). */
  block?: number | null
  selection?: ReaderSelection | null
}

/** A selection in the reader: by blocks where the reader knows them; in a
 *  PDF, the page and at most `MAX_SELECTION_QUOTE` of the selected words,
 *  which the service finds in its own copy of the page. */
export interface ReaderSelection {
  page: number
  from?: number | null
  to?: number | null
  quote?: string | null
}

/** The most of a PDF selection's words the reader sends. */
export const MAX_SELECTION_QUOTE = 400

// ── The quick model ──────────────────────────────────────────────────────
//
// The answers the small, fast model gives. Every one of them is a *proposal*
// drawn beside a field somebody already filled in or a record already saved —
// none of these types is ever written straight to the vault, and the core has
// already clamped each one by the time it gets here.

/** One switch in the settings pane's list of quick asks. */
export interface QuickAskRow {
  name: string
  label: string
  /** What this ask sends. The sentence somebody reads to decide. */
  blurb: string
  /** Which app it belongs to, for grouping. */
  app: string
  on: boolean
  defaultOn: boolean
}

/** Fields pulled out of a page: what a shelf wants to know about a thing. */
export interface QuickFields {
  creator: string
  year: number | null
  summary: string
  /** Only keys this kind declared; anything else was dropped in the core. */
  facts: Record<string, string>
}

export interface QuickKindFieldDraft {
  key: string
  label: string
}

/** A proposed shelf: what "Wines" looks like before anybody edits it. */
export interface QuickKindDraft {
  icon: string
  color: string
  wishlistVerb: string
  activeVerb: string
  doneVerb: string
  itemNoun: string
  fields: QuickKindFieldDraft[]
  source: string
}

/** Tags and a purpose, with the purpose already resolved to an id. */
export interface QuickLabels {
  tags: string[]
  purpose: Purpose | null
}

/** A task the model proposes: from a sentence, from a note, or as one step. */
export interface QuickTaskDraft {
  title: string
  dueDate: string | null
  dueTime: string | null
  priority: Priority | null
  estimateMinutes: number | null
  tags: string[]
}

/** Something with a time on it, read out of a sentence. */
export interface QuickEventDraft {
  title: string
  date: string | null
  start: string | null
  end: string | null
  location: string
  /** "every Tuesday", "daily": how it repeats, when the sentence said. */
  recurrence?: Recurrence | null
}

/** A number found in a sentence, against a tracker that may not exist yet. */
export interface QuickReading {
  /** `null` when it is proposing a tracker that does not exist yet. */
  trackerId: TrackerId | null
  name: string
  value: number
  at: string | null
  /** What the chip says, so it can be accepted without reasoning about units. */
  label: string
}

/** A proposed tracker, for the one made by the act of recording. */
export interface QuickTrackerDraft {
  name: string
  kind: TrackerKind
  unit: string
  scaleMax: number | null
  icon: string
  color: string
}

/** Somebody else's column names, mapped onto ours. Ours is the key. */
export interface QuickMapping {
  columns: Record<string, string>
}

/** One record a newly written goal might already cover. */
export interface QuickBackfillPick {
  taskId: TaskId
  title: string
}

/**
 * Who said a turn in a conversation.
 *
 * Named for the message rather than for the word "role" on its own, because
 * this application once had a `Role` that meant something quite different --
 * a part of your life, in `purpose`, an `Area` now. Two unrelated ideas
 * sharing a name in a file this widely imported is a bug waiting for
 * somebody in a hurry.
 */
export type MessageRole = 'user' | 'assistant' | 'tool' | 'system'

export interface ToolCall {
  id: string
  name: string
  arguments: unknown
}

/** Where a mail tool's own result named the thread it touched -- carried on
 *  the tool message that answers it, and on the live `toolFinished` event
 *  before that message is even saved, so the transcript can draw a link
 *  straight into Mail ("Archived: Plans for Saturday →") without parsing
 *  `content`, which is prose for a person, not data for a client. */
export interface MailLink {
  threadId: ThreadId
  subject: string
}

/** One link shown as a card: a page to open, or a video to play in the
 *  conversation. Everything the card draws is here, `site` included: it is
 *  worked out from `url`, so a card cannot say it goes somewhere it does not. */
export interface LinkCard {
  url: string
  title: string
  /** The address's host, or "YouTube". */
  site: string
  /** Who made it: a video's channel. Absent for a page. */
  by?: string
  /** The assistant's line on why this one. */
  note?: string
  price?: LinkPrice | null
  /** A picture of it, kept in the vault. */
  picture?: BlobId | null
  video?: LinkVideo | null
}

/** A price as the page gave it, on the day it was shown. */
export interface LinkPrice {
  /** A plain decimal: "29.95". */
  amount: string
  /** An ISO 4217 code. */
  currency: string
}

/** What it takes to play a video in place. */
export interface LinkVideo {
  /** Whose player. One this version does not know is drawn as a link. */
  provider: string
  id: string
  seconds?: number | null
  /** Seconds in to start from. */
  start?: number | null
}

export interface AgentMessage {
  id: MessageId
  conversationId: ConversationId
  role: MessageRole
  content: string
  toolCalls: ToolCall[]
  toolCallId: string | null
  /** Set on a tool turn whose tool failed, so it can be drawn as one
   *  without the interface parsing its prose. */
  failed: boolean
  /** See [[MailLink]]. `null` for every message but a successful mail
   *  write's own tool result. */
  mailLink?: MailLink | null
  /** Pictures the person sent with this message -- only ever on a `user`
   *  turn, each already made the size a model is shown. Absent when there
   *  are none: the Rust side leaves an empty list off the wire. */
  attachments?: Attachment[]
  /** Files in the files catalog this message carries: what somebody handed
   *  the assistant. A picture among them also has a small copy in
   *  `attachments`, which is what a model is shown. */
  files?: FileId[]
  /** The toolkits a routed assistant turn was offered beyond what it
   *  called, by name -- kept so later turns offer the same tools. Absent
   *  when none; the interface does not read it. */
  kits?: string[]
  /** Said aloud in a voice session rather than typed. Absent is typed. */
  spoken?: boolean
  /** Written by nobody's asking: a later turn counts it as a stranger's
   *  words. The interface does not read it. */
  heard?: boolean
  /** The links and videos a `show_links` put in the conversation -- only ever
   *  on the `tool` message answering it. */
  links?: LinkCard[]
  createdAt: string
}

/** A chat kept at hand for one subject, as an emoji in the Assistant's bar. */
export interface Pin {
  emoji: string
  /** When it was pinned: pins stay in this order, oldest first. */
  at: string
}

export interface Conversation {
  id: ConversationId
  title: string
  createdAt: string
  updatedAt: string
  /** The background job this thread is the transcript of, if it is one. */
  jobId?: JobId | null
  /** Started from the browser extension's side panel; a browser's narrow
   *  token may continue only such a thread. */
  fromBrowser?: boolean
  /** Kept for one subject. Nothing Jatayu says unasked is written in it, and
   *  nothing asked from elsewhere in the app lands in it. */
  pin?: Pin | null
  /** Begun by Jatayu to write to the person in: a week's worth to a chat. */
  fromAssistant?: boolean
}

/** A thread in the history list, with how long it is. */
export interface ConversationSummary extends Conversation {
  messages: number
}

export interface Memory {
  id: MemoryId
  text: string
  sourceId: ConversationId | null
  /** Written or edited by hand, so the assistant's own trimming leaves it. */
  pinned: boolean
  /** Who stands behind it. Absent means `'told'`. */
  origin?: MemoryOrigin
  /** `YYYY-MM-DD`. The last day the data supported an inferred memory. */
  lastSupported?: string | null
  /** What sort of thing this is. Absent means `'fact'`. */
  kind?: MemoryKind
  /** The topic it is filed under; absent is the inbox. */
  topicId?: MemoryTopicId | null
  /** What a worked-out memory rests on, one short line each. */
  evidence?: string[]
  /** For a worked-out one: what should happen if it is true. */
  prediction?: string | null
  /** How its prediction has held, oldest first. */
  tests?: PredictionTest[]
  /** The journal page it came from, when it came from one. */
  fromJournal?: JournalSource | null
  /** `YYYY-MM-DD`. When the assistant last said this one out loud. */
  raisedOn?: string | null
  createdAt: string
  updatedAt: string
}

/**
 * Layers of knowing somebody, from what was seen to what is judged. An
 * instruction is how they want the assistant to work; a pattern is what the
 * record shows repeating; a taste generalizes across them; a value is what
 * they said matters; a judgment is what the assistant thinks, with evidence,
 * and open to being struck out.
 */
export const MEMORY_KINDS = [
  'fact',
  'instruction',
  'pattern',
  'taste',
  'value',
  'judgment',
] as const
export type MemoryKind = (typeof MEMORY_KINDS)[number]

export interface PredictionTest {
  /** `YYYY-MM-DD`. */
  on: string
  held: boolean
  note: string
}

export interface JournalSource {
  journalId: JournalId
  /** `YYYY-MM-DD`. */
  day: string
}

/** One topic of memory: "Films" under "Tastes". Its summary is read into
 *  every prompt; what is filed under it is read when a conversation turns
 *  to it. */
export interface MemoryTopic {
  id: MemoryTopicId
  parentId?: MemoryTopicId | null
  name: string
  summary: string
  /** The owner wrote the summary: a dream files under it, never rewrites it. */
  pinned?: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

// What the assistant changed on its own, and can be undone for 30 days:
// `jatayu_core::agent::changes`.

export type ChangeArea = 'memory' | 'schedule' | 'goal'

/** Named so as not to clash with the `Change` an event carries. */
export interface AssistantChange {
  id: ChangeId
  at: string
  runId?: RoutineRunId | null
  /** The tool it made it with. */
  tool: string
  area: ChangeArea
  /** "Moved “Draft the Q1 plan” to Thursday". */
  summary: string
  why: string
  /** The records as they were; the interface only names them. */
  before?: ChangeBefore[]
  created?: ChangeRecord[]
  after?: ChangeStamp[]
  /** What it did to an event on an account's calendar. */
  event?: EventChange | null
  undoneAt?: string | null
}

/** An event as it was and as it was left: what an undo compares with what is
 *  on its server now, and puts back. */
export interface EventChange {
  calendarId: CalendarId
  eventId?: EventId | null
  /** Null for one it made. */
  before?: EventDraft | null
  after: EventDraft
  scope: EventScope
}

export type ChangeRecordKind =
  'memory' | 'memoryTopic' | 'task' | 'block' | 'note' | 'goal' | 'event'

export type ChangeRecord = { kind: ChangeRecordKind; id: string }

export type ChangeBefore =
  | { kind: 'memory'; value: Memory }
  | { kind: 'memoryTopic'; value: MemoryTopic }
  | { kind: 'task'; value: Task }
  | { kind: 'block'; value: TimeBlock }
  | { kind: 'note'; value: Note }
  | { kind: 'goal'; value: Goal }

export interface ChangeStamp {
  record: ChangeRecord
  updatedAt?: string | null
}

export interface ChangeQuery {
  since?: string | null
  area?: ChangeArea | null
  runId?: RoutineRunId | null
  includeUndone?: boolean
  limit?: number
}

export const MEMORY_ORIGINS = ['told', 'inferred', 'confirmed', 'rejected'] as const
/**
 * Told and confirmed memories are standing instructions. Inferred ones were
 * noticed by a dream and may be wrong. Rejected ones are kept as "do not
 * assume" so a later dream cannot learn them again.
 */
export type MemoryOrigin = (typeof MEMORY_ORIGINS)[number]

/**
 * A process the assistant was given for a certain kind of request -- plan a
 * trip, run a weekly review. Modelled on Claude's Agent Skills:
 * `description` is what the system prompt's index carries for every enabled
 * skill, and `instructions` is read in full only once `read_skill` asks for
 * it by name, which is what lets a vault hold as many of these as somebody
 * writes without crowding the prompt.
 */
export interface Skill {
  id: SkillId
  name: string
  /** When to use it, in one or two sentences -- not what it does once loaded. */
  description: string
  /** The process itself. Never sent with the prompt; only read_skill sees it. */
  instructions: string
  /** Off skills are left out of the prompt's index and cannot be loaded. */
  enabled: boolean
  /** The ready-made skill this is, by slug; absent when written here or by the assistant. */
  fromLibrary?: string
  /** Which shipped text a ready-made skill was saved against. The vault's to set, not ours. */
  shippedText?: string
  createdAt: string
  updatedAt: string
}

/**
 * A skill as it ships with the app, for Settings -> Skills to compare the
 * person's own copy with. The copy itself is in `list_skills`, switched on
 * until they say otherwise.
 */
export interface LibrarySkillEntry {
  /** Stable name of the shipped skill, passed back to restore it. */
  slug: string
  name: string
  description: string
  /** The shipped process, shown read-only as a preview. */
  instructions: string
  /** The one of `list_skills` that is this one; null only when `nameTaken`. */
  added: SkillId | null
  /** True when that skill's description and instructions still match the shipped text. */
  unchanged: boolean
  /** Another of the person's skills has this name, so this one stands aside for it. */
  nameTaken: boolean
}

/**
 * Why a `confirmationRequired` event is asking: `'destructive'` removes
 * something with no undo, `'outward'` reaches somebody who is not the
 * vault's owner (sending mail), `'search'` is `web_search` asked about
 * after mail was read this turn, and `'fetch'` is `read_web_page` asked to
 * open an address nobody gave it -- not the person, not a search, not a page
 * it read -- which is the shape a model talked into sending something out
 * would take. `'type'` is the browser about to type into a page -- always
 * asked, with the text, the field and the site -- and `'click'` is a click
 * in the browser after mail was read this turn. `'routine'` is a routine
 * about to be saved with instructions naming an address nobody gave -- its
 * runs would open it unasked. `'rewrite'` is a money rule, or a change to
 * more than twenty transactions, after a stranger's words -- a transfer's
 * memo, a mail -- were read this turn. `'mail'` is mail about to be moved to
 * Trash or Spam or snoozed, or a sender's mail filed or screened, after a
 * stranger's words and with nothing of the person's asking for it: the
 * subject's first line names the mail or the sender. `'connection'` is a tool on a connected
 * MCP server (Slack, Linear, ...) that its policy says to ask about -- the
 * subject names the connection, the tool and the arguments in full. `'keep'`
 * is something that every later prompt, or a run nobody watches, would read
 * as the person's own wishes -- a memory, the profile, a skill, a routine, a
 * task for the assistant, an accepted proposal -- written after a stranger's
 * words were read this conversation: the subject's first line says what, and
 * the lines after it are the whole text that would be saved. `'desktop'` is
 * the talk key's assistant about to type into the window the person was
 * working in, in another application -- asked unless their own words asked
 * for it with nothing of a stranger's in the turn; the subject is the whole
 * text. `'copy'` is the assistant about to put text on the clipboard of the
 * computer the person is at, after a stranger's words were read this turn --
 * what is copied is pasted next, into a terminal as easily as a mail; the
 * subject is the whole text. `'control'` is the assistant about to use the
 * mouse and keyboard in an application: the subject's first line says what it
 * wants ("Use the mouse and keyboard in Slack", "Click “Send” in Slack"), and
 * the lines after it give the goal and the steps. `'relay'` is the person's words, read back
 * before they go to a helper (a coding agent) Jatayu follows, when it was not
 * sure they were theirs, heard right or making sense: the subject's first line
 * is `To <helper>: "<words>"`, and a second line, when there is one, says why.
 * `'own_browser'` is a page about to be read in the browser the person uses,
 * signed in if they are, because its site refused every other way: the subject
 * is the address, and a yes covers its site from then on. `'place'` is the
 * assistant about to go somewhere on this computer, `'place_name'` about to
 * remember what the person calls a place, and `'enter'` about to press Enter in
 * one: each subject is one line ("Go to Nick Alvarez in Slack"). `'learn_app'`
 * is leave to learn an application: the first line is its name, each next line
 * one thing that will happen. `'shortcuts'` is leave to use its keys: the name,
 * then a line for each key and the website it is from. The last two are
 * answered only by pressing a button.
 * See `jatayu_assistant::tools::mail`'s module docs in the
 * assistant crate, `ConfirmGate` in the service, and the service's `browser`
 * module, for the whole of the reasoning behind each.
 */
export const CONFIRM_KINDS = [
  'destructive',
  'outward',
  'search',
  'fetch',
  'type',
  'click',
  'routine',
  'rewrite',
  'mail',
  'connection',
  'keep',
  'desktop',
  'copy',
  'control',
  'relay',
  'own_browser',
  'place',
  'place_name',
  'enter',
  'learn_app',
  'shortcuts',
] as const
export type ConfirmKind = (typeof CONFIRM_KINDS)[number]

/**
 * One thing that happened during a turn.
 *
 * Arrives over a channel as the turn runs rather than all at once at the end
 * -- see `send_message` in the Rust shell. `finished` and `failed` are the
 * two terminal ones, and exactly one of them always arrives.
 */
export type AgentEvent =
  | { type: 'started'; messageId: MessageId }
  | { type: 'delta'; text: string }
  /**
   * The model's last step came back broken -- a tool call cut off, a dropped
   * connection -- and is being asked for again. `text` is the reply as it
   * stood before that step, and replaces what the deltas have drawn.
   */
  | { type: 'retrying'; text: string }
  /**
   * A fragment of the model's own reasoning, when the provider streams any
   * -- most local models do, most hosted ones do not. Drawn folded, and not
   * kept: it is how the turn got to its answer, not part of the answer.
   */
  | { type: 'thinking'; text: string }
  /**
   * The model has begun writing a call to `name` and has not finished its
   * arguments yet. A long note can take many seconds to write, and without
   * this the panel would have nothing to say for all of them.
   */
  | { type: 'toolPreparing'; callId: string; name: string }
  | { type: 'toolStarted'; callId: string; name: string; arguments: unknown }
  | {
      type: 'toolFinished'
      callId: string
      name: string
      ok: boolean
      summary: string
      /** See [[MailLink]]. */
      mailLink?: MailLink | null
      /** The pictures a `generate_image` or `draw_illustration` made and
       *  kept in Files, drawn with the reply. Absent for every other tool. */
      files?: FileId[]
      /** The links and videos a `show_links` made cards of, drawn with the
       *  reply. Absent for every other tool. */
      links?: LinkCard[]
    }
  | {
      type: 'confirmationRequired'
      callId: string
      name: string
      subject: string
      arguments: unknown
      /** Why this is being asked -- see `ConfirmKind` below. */
      kind: ConfirmKind
      /**
       * Whether the card may offer "later" beside confirm and decline: the
       * tool has a proposal form to park into. `false` for `'search'`,
       * which has none. See `docs/plans/dreaming.md`'s Phase 5.
       */
      canPark: boolean
      /**
       * The website "Always allow" would add to the safe websites, set only
       * on a `'fetch'` whose address is not on one already. Answered with
       * `confirmToolCall(callId, true, false, true)`.
       */
      site?: string | null
    }
  | { type: 'finished'; messageId: MessageId }
  | { type: 'failed'; message: string }
