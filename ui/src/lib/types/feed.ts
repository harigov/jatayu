import type { FileEntry, FileId } from './files'
import type { BlobId, ConsumptionId, ItemId, NewsSourceId, QueueEntryId, StoryId } from './ids'
import type { Item, Progress } from './library'
import type { MailMessageId } from './mail'

// ── The Feed ─────────────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::news` and the wire types of
// `jatayu-service/src/domains/news.rs`. "Feed" is the app; `news` is the
// domain, because `feed` already means a subscribed calendar.

/** Which Hacker News list a source follows. */
export const HN_LISTS = ['front', 'show', 'ask', 'top'] as const
export type HnList = (typeof HN_LISTS)[number]

/** Where a source's stories come from. */
export type SourceKind =
  | { type: 'web'; url: string }
  | { type: 'hackerNews'; list: HnList; minPoints: number }
  /** One sender's mail; with a name, only the newsletter it sends under that display name. */
  | { type: 'mail'; sender: string; name?: string }
  /** Every newsletter in Mail, but for senders followed on their own. */
  | { type: 'newsletters' }
  /** The results of every stock in Money whose earnings are followed. */
  | { type: 'earnings' }

/** How long a source's stories are kept, in days. */
export interface Retention {
  readDays: number
  unreadDays: number
}

/** Something somebody chose to follow. */
export interface NewsSource {
  id: NewsSourceId
  kind: SourceKind
  title: string
  /** The sidebar folder. Empty for none. */
  folder: string
  siteUrl: string
  /** The site's icon, in the blob store. */
  icon?: BlobId | null
  /** Load a story's pictures when it is opened. */
  images: boolean
  /** Extract the linked article for every new story. */
  fullText: boolean
  /** Mail-backed only: archive each new issue on arrival. */
  keepOutOfInbox: boolean
  /** Words that drop a story whose title has one. */
  mute: string[]
  /** `null`/absent is the default: 30 days read, 90 unread. */
  retention?: Retention | null
  paused: boolean
  sortOrder: number
  /** Followed by the assistant: fetched from the internet only. Absent for the person's own. */
  addedByAssistant?: boolean
  /** A podcast: its own say over downloads and keeping. Absent for anything else. */
  podcast?: PodcastSettings | null
  /** Marked as a feed by the person, so the refresher's auto-classification leaves it a feed. */
  notPodcast?: boolean
  /** Found by the Newsletters source rather than followed: unfollowing it says it is not a newsletter. */
  found?: boolean
  /** Mail sources only: move an issue's email to Trash when it is cleaned up (unless starred). */
  trashMail?: boolean
  /** What is done by itself with each new story. Absent: the defaults. */
  automation?: Automation
  createdAt: string
  updatedAt: string
}

/** What a source does by itself with each new story. */
export interface Automation {
  /** Summarise it. Absent: the kind's default (on for a podcast, off otherwise). */
  summarize?: boolean | null
  /** Make an article into audio. A podcast ignores it. */
  audio?: boolean
}

/** The sidebar's three kinds of feed. */
export type FeedKind = 'feed' | 'newsletter' | 'podcast'

/** A source with what the sidebar draws beside it. */
export interface SourceSummary {
  source: NewsSource
  unread: number
  total: number
  lastOk?: string | null
  /** Why the last fetch failed. Absent while healthy. */
  lastError?: string | null
  nextAt?: string | null
}

/** Another source a stored story also arrived from. */
export interface Also {
  sourceId: NewsSourceId
  score?: number | null
  comments?: number | null
  discussionUrl: string
}

/** One story: the light half, enough to draw a row. */
export interface Story {
  id: StoryId
  sourceId: NewsSourceId
  key: string
  title: string
  url: string
  author: string
  publishedAt: string
  fetchedAt: string
  /** Plain text, at most 400 characters. */
  summary: string
  imageUrl: string
  /** Hacker News points. */
  score?: number | null
  /** Hacker News comment count. */
  comments?: number | null
  discussionUrl: string
  also: Also[]
  /** Newsletters: the mail message this story is. */
  mailMessage?: MailMessageId | null
  /** A podcast episode: the file the feed named. */
  media?: Enclosure | null
  /** What it has in the files folder. Absent when nothing. */
  files?: StoryFiles
  /** An episode's topics and ads, once found. Absent until then. */
  topics?: EpisodeTopics | null
  read: boolean
  saved: boolean
  /** A body is stored: the feed carried content, or an article was extracted. */
  hasBody: boolean
  expired: boolean
}

/** Where a page of stories ends. */
export interface StoryCursor {
  publishedAt: string
  id: StoryId
}

/** Filter and page for `list_stories`. All filters are ANDed. */
export interface StoryQuery {
  /** Empty or absent: every source. */
  sources?: NewsSourceId[]
  unreadOnly?: boolean
  savedOnly?: boolean
  since?: string | null
  before?: StoryCursor | null
  /** 0 or absent: 50. At most 500. */
  limit?: number
}

/** One page of stories, newest first. */
export interface StoryPage {
  stories: Story[]
  /** Where the next page starts. Absent on the last. */
  next?: StoryCursor | null
}

/** What `add_news_source` is asked to follow. */
export type NewSource =
  /** `site` is what a directory hit named, for when its address is dead. */
  | { type: 'web'; url: string; title?: string; folder?: string; site?: string }
  | {
      type: 'podcast'
      url: string
      title?: string
      folder?: string
      directoryId?: string
      author?: string
    }
  | { type: 'hackerNews'; list: HnList; minPoints?: number; folder?: string }
  | { type: 'mail'; sender: string; title?: string; folder?: string }
  | { type: 'newsletters'; folder?: string }

/** A feed found at an address somebody pasted. */
export interface FoundFeed {
  url: string
  title: string
}

/** What one source's refresh did. */
export interface RefreshReport {
  sourceId: NewsSourceId
  inserted: number
  notModified: boolean
  error: string | null
}

/** What an OPML import did. Not the transfer's `ImportReport`. */
export interface OpmlImportReport {
  /** Sources followed that were not before. */
  added: number
  /** Outlines already followed, or not a feed. */
  skipped: number
}

/** Someone who sends newsletters to one of this vault's inboxes. */
export interface NewsletterSender {
  email: string
  name: string
  messages: number
  followed: boolean
}

// ── Podcasts, Up Next, and what was read and heard ───────────────────────
//
// `jatayu_core::news::{podcast, listening, settings}` and the wire types of
// `domains/{podcasts,downloads,upnext,ranking}.rs`. See
// `docs/plans/podcasts.md`.

/** The file a story carries: a podcast episode's audio or video. */
export interface Enclosure {
  url: string
  /** As the feed said, lower-cased. Empty when it said nothing. */
  mime: string
  length?: number | null
  durationMs?: number | null
  /** The publisher's own transcript. Empty when none. */
  transcriptUrl: string
  transcriptMime: string
  episode?: number | null
  season?: number | null
}

export type EnclosureKind = 'audio' | 'video'

/** A story's files in the files folder. */
/** What an episode's topics were made from. */
export type TopicsOrigin = 'chapters' | 'model'

/** One topic of an episode: it runs until the next begins, the last to the end. */
export interface Topic {
  startMs: number
  title: string
}

/** One stretch of advertising in an episode. */
export interface AdBreak {
  startMs: number
  /** Where the show itself carries on. */
  endMs: number
  /** Who it is for, when that was said. */
  sponsor?: string
}

/** An episode's topics and ads, as kept on its story. */
export interface EpisodeTopics {
  /** In order, the first from the start. Never empty. */
  topics: Topic[]
  /** In order, none overlapping. */
  ads?: AdBreak[]
  origin: TopicsOrigin
  /** The file they were read from: the transcript, or the recording for its own chapters. */
  from: FileId
  madeAt: string
}

export interface StoryFiles {
  /** The episode, downloaded. */
  media?: FileId | null
  /** What was said in it, as Markdown with times. */
  transcript?: FileId | null
  /** The article kept as Markdown once read or heard. */
  text?: FileId | null
  /** The article turned into audio. */
  audio?: FileId | null
  /** A summary of an article, as Markdown. An episode's summary is its body. */
  summary?: FileId | null
}

/**
 * One document of a story's pane, as the news body route's `?part=` names it:
 * an episode's show notes or transcript, or the summary of an article (an
 * episode's is the article written from its transcript). No part is the body.
 */
export type StoryPart = 'notes' | 'transcript' | 'summary'

export type DownloadPolicy = { type: 'off' } | { type: 'newest'; count: number } | { type: 'all' }

export type KeepPolicy =
  { type: 'forever' } | { type: 'afterPlayed'; days: number } | { type: 'newest'; count: number }

export type TranscribePolicy = 'off' | 'whenDownloaded' | 'whenPlayed'

/** One show's overrides. Every field absent or `null` follows the Feed's defaults. */
export interface PodcastSettings {
  download?: DownloadPolicy | null
  keep?: KeepPolicy | null
  queueNew?: boolean | null
  transcribe?: TranscribePolicy | null
  /** Playback speed for this show. */
  speed?: number | null
  skipIntroS?: number | null
  author: string
  directoryId?: string | null
}

/** What every show downloads and keeps unless it says otherwise. */
export interface PodcastDefaults {
  download: DownloadPolicy
  keep: KeepPolicy
  queueNew: boolean
  transcribe: TranscribePolicy
}

/** One yes/no question the ranking asks, with a weight from -3 to 3. */
export interface Criterion {
  id: string
  text: string
  weight: number
}

export interface Ranking {
  enabled: boolean
  criteria: Criterion[]
  /** Also ask whether a story helps with an active goal. */
  goals: boolean
  /** How far back Recommended looks, in days. */
  windowDays: number
}

/** Settings → Feed. */
export interface FeedSettings {
  podcasts: PodcastDefaults
  ranking: Ranking
  /** Keep every article read or heard as Markdown under Feed/Articles. */
  keepRead: boolean
  /** Keep Up Next at least this long from Recommended. Absent: never. */
  autofill?: number | null
  /** Play the next thing when one ends. */
  autoplay: boolean
  /** Pick up what was playing when a conversation that paused it ends. */
  resumeAfterVoice: boolean
  /** Find the topics and ads of an episode being played, to jump between and over. */
  topics: boolean
  /** Step over an ad by itself, rather than offering to. */
  skipAds: boolean
  skipBackS: number
  skipForwardS: number
  /** How long stories are kept, by kind, when their source does not say. Removes from the Feed only. */
  cleanup: CleanupDefaults
  /** Newsletters unfollowed after the Newsletters source found them: not found again. */
  notNewsletters?: NewsletterRef[]
  /** Descriptions suggested for the ranking, waiting for an answer. Written by the Feed only. */
  suggestions?: CriterionSuggestion[]
  /** Suggestions declined, lower-cased: never suggested again. Written by the Feed only. */
  declined?: string[]
  /** When suggestions were last made. */
  suggestedAt?: string | null
  /** More or less of a source than what was read says. Written by `setSourceLean` only. */
  leans?: SourceLean[]
}

/** A description the Feed suggests for the ranking, from what was finished and dropped. */
export interface CriterionSuggestion {
  id: string
  text: string
  /** -3 to 3, as a criterion's. */
  weight: number
  /** What it was drawn from: "You finished 6 episodes like this". */
  because: string
}

/** Somebody's own say over how much of one source they want. */
export interface SourceLean {
  source: NewsSourceId
  /** -1 less of it, 1 more of it. */
  lean: number
}

/** How long stories are kept when their source does not say. */
export interface CleanupDefaults {
  /** Web feeds, Hacker News and podcasts' episodes. */
  feeds: Retention
  /** Newsletters. Stories only: mail is never touched by this. */
  newsletters: Retention
}

/** One newsletter: a sender and the display name it sends this one under (none: its nameless mail). */
export interface NewsletterRef {
  sender: string
  name?: string
}

/** Something to read, hear or watch. */
export type ContentRef =
  { type: 'story'; id: StoryId } | { type: 'file'; id: FileId } | { type: 'item'; id: ItemId }

export type ConsumeMode = 'read' | 'listen' | 'watch'

export type AddedBy = 'person' | 'show' | 'recommended' | 'daily' | 'assistant'

/** Where a new entry goes in Up Next. */
export type QueuePlace = { type: 'end' } | { type: 'next' } | { type: 'before'; id: QueueEntryId }

export interface QueueEntry {
  id: QueueEntryId
  what: ContentRef
  title: string
  source: string
  mode: ConsumeMode
  durationMs?: number | null
  addedBy: AddedBy
  addedAt: string
  sortOrder: number
}

/** A stretch of a recording, in ms from its start. */
export interface Span {
  startMs: number
  endMs: number
}

/** Something read, heard or watched, and how much of it. */
export interface Consumption {
  id: ConsumptionId
  what: ContentRef
  title: string
  source: string
  url: string
  mode: ConsumeMode
  firstAt: string
  lastAt: string
  /** 0 to 1. */
  progress: number
  finished: boolean
  finishedAt?: string | null
  positionMs?: number | null
  durationMs?: number | null
  heard?: Span[]
  textFile?: FileId | null
  mediaFile?: FileId | null
  /** Where a reading aloud got to: the sentence to pick up from. */
  sentence?: number | null
  /** How far down the page a reader got, 0 to 1: where to open it again. */
  scroll?: number | null
  /** A document in the reader: the page somebody is on, from 1. */
  page?: number | null
  /** A document in the reader: how many pages it has, when known. */
  pages?: number | null
}

export interface ConsumedQuery {
  since?: string | null
  until?: string | null
  finishedOnly?: boolean
  /** Only what was not finished. */
  unfinishedOnly?: boolean
  /** 0 or absent: 50. At most 500. */
  limit?: number
}

/** What a player, the reader or Listen reports. */
export interface ProgressReport {
  what: ContentRef
  mode: ConsumeMode
  positionMs?: number | null
  durationMs?: number | null
  /** The stretch played since the last report. */
  heard?: Span | null
  /** 0 to 1, for what has no clock. */
  progress?: number | null
  finished?: boolean | null
  /** Where a reading aloud is: the sentence to pick up from. */
  sentence?: number | null
  /** How far down the page a reader is, 0 to 1. */
  scroll?: number | null
}

/** What the player plays for an Up Next entry. */
export interface Playable {
  fileId: FileId
  kind: EnclosureKind
  durationMs?: number | null
  startMs?: number | null
}

export interface QueueItem {
  entry: QueueEntry
  story?: Story | null
  sourceTitle: string
  file?: FileEntry | null
  item?: Item | null
  consumption?: Consumption | null
  /** Absent for an article: heard through Listen, or read. */
  play?: Playable | null
  downloading: boolean
}

export interface QueueView {
  items: QueueItem[]
}

/** One show the podcast directory knows. */
export interface PodcastHit {
  directoryId: string
  title: string
  author: string
  feedUrl: string
  /** An address the webview may load. Empty when none. */
  artwork: string
  genre: string
  episodes?: number | null
  explicit: boolean
  followed: boolean
}

export interface PodcastGenre {
  id: number
  name: string
}

/** One feed a search found. */
export interface FeedHit {
  feedUrl: string
  title: string
  siteUrl: string
  description: string
  subscribers?: number | null
  icon: string
  followed: boolean
}

export type DownloadState = 'waiting' | 'downloading' | 'failed'

export interface DownloadStatus {
  storyId: StoryId
  title: string
  state: DownloadState
  received: number
  total?: number | null
  error?: string | null
}

/** One thing somebody is partway through: in the Feed, in Files or on a shelf. */
export interface InProgress {
  what: ContentRef
  title: string
  /** The show, the feed, the shelf, or the folder in Files. */
  source: string
  mode: ConsumeMode
  /** When it was last read, heard or watched (an item with no record: last changed). */
  lastAt: string
  /** 0 to 1; 0 when it cannot be told. */
  progress: number
  /** The Feed's record of how far: where to pick up from. Absent for an item kept only on its shelf. */
  consumption?: Consumption | null
  /** The story, while the Feed still has it. */
  story?: Story | null
  /** A library item's own progress, in its own unit. */
  itemProgress?: Progress | null
}

/** How much somebody would want one story, and why. */
export interface StoryInterest {
  id: StoryId
  /** -1 to 1. */
  score: number
  /** A criterion answered yes, a goal, "You finish most of The Daily". */
  reasons: string[]
  /** Whether the criteria as they are now have been answered for it. */
  ranked: boolean
}

/** A list sorted For me: one page, best first. */
export interface ForMePage {
  stories: Story[]
  /** One per story, in the same order. */
  interest: StoryInterest[]
  /** How many wait for the criteria to be answered; the order improves as they are. */
  waiting: number
}

/** One story Recommended offers. */
export interface Recommendation {
  story: Story
  sourceTitle: string
  /** -1 to 1; absent until ranked against the current criteria. */
  score?: number | null
  /** -1 to 1: the blend of the criteria's rank, what is done with the show, and how new. What Recommended is ordered by. */
  interest: number
  /** The criteria it answered yes to. */
  reasons: string[]
  queued: boolean
  progress?: number | null
}

/** Background work on the Feed's behalf: a transcript, an article, an audio version, a summary. */
export interface WorkItem {
  kind: 'transcript' | 'article' | 'audio' | 'summary' | 'topics'
  storyId?: StoryId | null
  fileId?: FileId | null
  title: string
  state: 'waiting' | 'working' | 'failed'
  /** 0 to 1, when it can be told. */
  progress?: number | null
  error?: string | null
}

/**
 * What a transcript being made has come to so far: one stretch of the episode,
 * and what is said in it. There are two while the beginning is still being
 * heard after the place somebody was listening at.
 */
export interface HeardPart {
  /** Where in the episode it begins. */
  fromMs: number
  paragraphs: HeardParagraph[]
}

export interface HeardParagraph {
  startMs: number
  text: string
}

export interface RankingStatus {
  judge?: 'decision' | 'small' | null
  ranked: number
  waiting: number
  problem?: string | null
}
