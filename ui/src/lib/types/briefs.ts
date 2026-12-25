import type { FileId } from './files'
import type {
  CalendarId,
  ConversationId,
  EventId,
  NewsSourceId,
  RoutineId,
  RoutineRunId,
  StoryId,
  TaskId,
  TrackerId,
  ItemId,
} from './ids'
import type { ThreadId } from './mail'
import type { Priority } from './tasks'
import type { Delivered, Weekday } from './templates'

// ── Briefs ───────────────────────────────────────────────────────────────
//
// The morning brief and the evening one: a routine the application owns,
// whose run keeps the brief it wrote. Mirrors `jatayu_core::brief`.

export const BRIEF_KINDS = ['morning', 'evening', 'weekly', 'podcast'] as const
/** Which brief: before the day, at the end of it, the week ahead (Sundays), or the daily podcast. */
export type BriefKind = (typeof BRIEF_KINDS)[number]

export const BRIEF_SECTIONS = [
  'review',
  'week',
  'schedule',
  'people',
  'tasks',
  'mail',
  'weather',
  'goals',
  'tidbit',
  'occasions',
  'reading',
  'growth',
] as const
/** One part of a brief the person can switch on or off and put in order. */
export type BriefSection = (typeof BRIEF_SECTIONS)[number]

export const BRIEF_LENGTHS = ['short', 'standard', 'long'] as const
/** How long a brief is: about 1½, 3½ or 7 minutes to hear. */
export type BriefLength = (typeof BRIEF_LENGTHS)[number]

/** What a brief routine is set to, held on its kind. */
export interface BriefSpec {
  brief: BriefKind
  /** In the order they appear. */
  sections: BriefSection[]
  length: BriefLength
  /** The daily podcast's own; only on a `podcast` brief. */
  podcast?: PodcastBrief | null
}

/** What the daily podcast is made from. */
export interface PodcastBrief {
  /** The Feed's sources it covers; empty is every source followed. */
  sources: NewsSourceId[]
  /** About how long it runs. */
  minutes: number
  /** Who says it; one narrator today. */
  speakers: ScriptSpeaker[]
}

/** One voice in a script. */
export interface ScriptSpeaker {
  id: string
  name: string
  /** The local voice's speaker; absent is the voice chosen in Settings → Models. */
  voice?: string | null
}

/** Something written to be heard: who says what, in order. */
export interface Script {
  title: string
  speakers: ScriptSpeaker[]
  lines: ScriptLine[]
}

export interface ScriptLine {
  speaker: string
  text: string
  /** The story it is about. */
  about?: StoryId | null
}

/** A brief, as kept on the run that wrote it. */
export interface Brief {
  kind: BriefKind
  /** The day it was made on, `2026-11-21`. */
  day: string
  /** The shape of the day, in one sentence. May hold **bold**. */
  headline: string
  /** The written brief, a section at a time. */
  parts: BriefPart[]
  /** The same brief written to be heard. */
  spoken: string
  /** The daily podcast: who says what. */
  script?: Script | null
  /** The daily podcast rendered: its audio file under Feed/Daily. */
  audio?: FileId | null
  /** What it was written from: what the pictures are drawn from. */
  digest: BriefDigest
}

/** One section of a written brief. `body` is Markdown. */
export interface BriefPart {
  section?: BriefSection | null
  title: string
  body: string
  /** From Money or Health: shown here, and never to a model. */
  private?: boolean
}

/** The facts a brief was written from. Every list may be empty. */
export interface BriefDigest {
  kind: BriefKind
  day?: string | null
  /** The day the schedule, tasks and weather are about: today in the
   *  morning and the weekly brief, tomorrow in the evening. */
  ahead?: string | null
  /** The weekly brief's last day: the window is `day` to `until`. */
  until?: string | null
  /** The weekly brief's days ahead, one per day after today. */
  week: BriefDay[]
  zone: string
  madeAt?: string | null
  firstName: string
  sections: BriefSection[]
  events: BriefEvent[]
  blocks: BriefBlock[]
  free: FreeStretch[]
  people: BriefPerson[]
  due: BriefTask[]
  overdue: BriefTask[]
  overdueCount: number
  done: BriefTask[]
  met: string[]
  karmaToday?: number | null
  /** The evening's: meeting notes finished today, "Title (note id)". Read by
   *  the model, not drawn. Absent on a brief kept before it existed. */
  meetingNotes?: string[]
  /** The weekly brief's: where last week's time went, by area, one line each. */
  areasLastWeek?: string[]
  /** The weekly brief's: how each active goal stands, one line each. */
  goalProgress?: string[]
  /** The weekly brief's: tasks due last week and still open. */
  slipped?: string[]
  mail: BriefThread[]
  unreadImportant: number
  weather?: BriefWeather | null
  goals: BriefGoal[]
  /** Each active goal as the model read it: title (area), the first line of
   *  its notes, and the day it is hoped true by. */
  activeGoals: string[]
  occasions: BriefOccasion[]
  stories: BriefStory[]
  previous?: string | null
  /** Why a section asked for has nothing in it. */
  gaps: string[]
  /** The daily podcast's: what it covers. Only on a podcast brief. */
  podcast?: PodcastDigest | null
  // The rest are absent on a brief kept before they existed: read a missing
  // one as empty.
  /** The kind of day `ahead` is. */
  dayKind?: DayKind
  /** The last of the days off, on a brief written the evening before them. */
  offUntil?: string | null
  /** What needs them, in the order the first part numbers it. */
  needs?: BriefEntry[]
  /** What is worth doing, a bullet each in the "Worth doing" part. */
  worth?: BriefEntry[]
  /** Money's and Health's: what renews and what runs out. Never given to a model. */
  upkeep?: BriefEntry[]
  /** What comes right after those, which the brief names in one line. */
  next?: BriefEntry[]
  /** How much more is on their list than the brief says. */
  leftOut?: number
}

/** `quiet` is a hard day: what has to be done, and no suggestions. */
export type DayKind = 'working' | 'off' | 'quiet'

export type BriefEntryKind = 'reply' | 'nudge' | 'task' | 'news' | 'occasion' | 'person' | 'errands'

/** One thing a brief says, chosen by the app. */
export interface BriefEntry {
  id: string
  /** What it is from one day to the next; a tap is kept under it. */
  key: string
  kind: BriefEntryKind
  title: string
  who: string
  by?: string | null
  byTime?: string | null
  threadId?: ThreadId | null
  taskId?: TaskId | null
  eventId?: EventId | null
  itemId?: ItemId | null
  /** Where it was answered outside the app. */
  link?: string | null
}

/** What somebody told their briefs about their life. */
export interface HouseRules {
  daysOff: Weekday[]
  /** By the name a calendar gives them. */
  festivals: string[]
  /** Who comes before anybody else, by name. */
  first: string[]
  /** Evenings kept free. */
  evenings: Weekday[]
  /** Look in the connected services for what has moved on. Off unless set. */
  connections: boolean
}

export interface BriefMark {
  key: string
  on: string
}

/** What briefs are steered by: the house rules, and what has been tapped. */
export interface BriefBook {
  rules: HouseRules
  inHand: BriefMark[]
  notThem: ItemId[]
  /** Days kept quiet. */
  quiet: string[]
}

/** A tap on a brief, or with `on: false` its undoing. */
export type BriefTap =
  | { what: 'inHand'; key: string; on: boolean }
  | { what: 'notThem'; itemId: ItemId; on: boolean }
  | { what: 'quiet'; day: string; on: boolean }

/** What a daily podcast was made from. */
export interface PodcastDigest {
  minutes: number
  words: number
  /** How far back it looked. */
  since?: string | null
  speakers: ScriptSpeaker[]
  stories: PodcastStory[]
  /** The sources the stories are from, by name. */
  sources: string[]
  /** How many more arrived than fit. */
  leftOut: number
  /** How many were already read or heard, and so left out. */
  heardAlready: number
}

/** One story a daily podcast may tell. */
export interface PodcastStory {
  storyId: StoryId
  title: string
  source: string
  url: string
  publishedAt: string
  episode: boolean
  excerpt: string
  from: 'transcript' | 'article' | 'newsletter' | 'summary' | 'title'
}

export interface BriefEvent {
  id: EventId
  calendarId: CalendarId
  title: string
  start: string
  end: string
  allDay: boolean
  location: string
  /** The calendar's colour. */
  color: string
  calendar: string
  guests: string[]
  organizer: string
  busy: boolean
  video: boolean
  clash: boolean
}

export interface BriefBlock {
  title: string
  start: string
  end: string
  purpose: string
}

export interface FreeStretch {
  start: string
  end: string
  minutes: number
}

export interface BriefPerson {
  name: string
  email: string
  meetings: string[]
  nextAt?: string | null
  relationship: string
  company: string
  circle: string
  lastContact?: string | null
  lastNote?: BriefNoteRef | null
  waitingOnYou: boolean
}

export interface BriefNoteRef {
  title: string
  day: string
  excerpt: string
}

export interface BriefTask {
  id: TaskId
  title: string
  due?: string | null
  dueTime?: string | null
  priority: Priority
  purpose: string
  estimateMinutes?: number | null
  /** A deadline nobody can move. Absent is false. */
  timeSensitive?: boolean
}

/** Which way a thread is waiting. */
export type MailWaiting = 'onYou' | 'onThem' | 'unread'

export interface BriefThread {
  threadId: ThreadId
  subject: string
  with: string
  waiting: MailWaiting
  since: string
}

export interface BriefWeather {
  place: string
  temperatureUnit: string
  windUnit: string
  precipitationUnit: string
  now?: number | null
  nowCondition: string
  condition: string
  high?: number | null
  low?: number | null
  rainChance?: number | null
  rain?: number | null
  wind?: number | null
  gusts?: number | null
  sunrise: string
  sunset: string
  /** The weekly brief's days ahead. Empty for the others. */
  outlook: BriefWeatherDay[]
}

/** One day of a week's forecast, as the weekly brief keeps it. */
export interface BriefWeatherDay {
  date: string
  condition: string
  high?: number | null
  low?: number | null
  rainChance?: number | null
}

/** One day of the week ahead, for the weekly brief. */
export interface BriefDay {
  date: string
  /** Timed, busy events, and the minutes they take. */
  meetings: number
  minutes: number
  /** All-day events: a trip, a holiday. */
  allDay: string[]
  /** The day's timed events, in order, at most five. */
  events: BriefDayEvent[]
  /** Task titles due that day. */
  due: string[]
}

export interface BriefDayEvent {
  title: string
  start: string
  end: string
  guests: number
  location: string
  color: string
}

export interface BriefGoal {
  trackerId: TrackerId
  name: string
  color: string
  icon: string
  target: string
  value: number
  aim?: number | null
  limit: boolean
  from: string
  to: string
  standing: 'short' | 'within' | 'over'
  onPace?: number | null
}

export interface BriefOccasion {
  name: string
  what: 'birthday' | 'catchUp'
  date?: string | null
  lastContact?: string | null
  daysOver: number
  circle: string
}

export interface BriefStory {
  storyId: StoryId
  title: string
  source: string
  url: string
  publishedAt: string
  summary: string
}

/** How a run ended. */
export type Outcome = 'running' | 'done' | 'failed' | 'skipped'

/** One run of a routine. */
export interface RoutineRun {
  id: RoutineRunId
  routineId: RoutineId
  /** What the routine was called when it ran, so a log row survives a rename. */
  routineName: string
  /** The scheduled moment this run is for. Absent when somebody asked by hand. */
  slot?: string | null
  startedAt: string
  finishedAt?: string | null
  outcome: Outcome
  /** Why it failed or was skipped. Empty when it simply worked. */
  reason: string
  /** What it was about: the meeting, the task. Only query triggers set one. */
  subject?: string | null
  /** The transcript, openable in the rail. Absent if it never reached the model. */
  conversationId?: ConversationId | null
  /** The model's last message: what it has to say for itself. */
  summary: string
  /** Whether anybody has looked at it. The count on the app bar. */
  seen: boolean
  steps: number
  /** Where the result was sent besides the app. Absent when it went nowhere
   *  else. */
  delivered?: Delivered[]
  /** What a brief's run wrote, taken apart. Only a brief's finished run has one. */
  brief?: Brief | null
}

export interface RunQuery {
  routineId?: RoutineId | null
  outcomes?: Outcome[]
  unseen?: boolean | null
  since?: string | null
  limit?: number | null
}
