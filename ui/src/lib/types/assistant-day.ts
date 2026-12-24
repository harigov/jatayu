// ── The assistant's day ──────────────────────────────────────────────────
// `jatayu_core::agent::proactive`: the assistant as part of the person's
// life, while it dreams. See docs/plans/behaviour-change.md.

/** How hard the assistant pushes. */
export type Push = 'gentle' | 'steady' | 'firm'

/** Which priority. */
export type PriorityHorizon = 'month' | 'week' | 'day'

/** One priority as said, and when. */
export interface Stated {
  text: string
  setOn: string
  at: string
}

export interface StatedPriorities {
  month?: Stated | null
  week?: Stated | null
  day?: Stated | null
}

/** A priority as it reads today. `fresh` is false when left over from an earlier month/week/day. */
export interface CurrentPriority {
  text: string
  setOn: string
  fresh: boolean
}

export interface CurrentPriorities {
  month?: CurrentPriority | null
  week?: CurrentPriority | null
  day?: CurrentPriority | null
}

/** Days when habits are not expected: they drop out of streaks, and the assistant lets the person be. */
export interface Pause {
  from: string
  /** Inclusive. */
  to: string
  why?: string
}

export type ContactChannel = 'desktop' | 'phone' | 'voice' | 'call' | 'silent'
export type ContactFloor = 'start' | 'end'
export type ContactOutcome = 'held' | 'sent' | 'answered' | 'ignored' | 'failed'

/** One time the assistant reached them, and what came of it. */
export interface Contact {
  id: string
  at: string
  channel: ContactChannel
  text: string
  spoken?: string | null
  choices?: string[]
  /** The assistant's own reason for this moment, place and way. */
  whyNow: string
  about?: string | null
  floor?: ContactFloor | null
  expectsReply: boolean
  outcome: ContactOutcome
  answer?: string | null
  settledAt?: string | null
}

export interface NextWake {
  at: string
  reason: string
}

export interface DayBounds {
  date: string
  first: string
  last: string
}

export interface Usual {
  /** `HH:MM:SS` */
  first: string
  last: string
  days: number
}

export interface DeskSeen {
  lastActive?: string | null
  activeNow: boolean
  idleMinutes?: number | null
  windowFocused: boolean
  app?: string | null
  locked: boolean
  micInUse: boolean
  dnd: boolean
}

export interface EventLine {
  title: string
  start: string
  end: string
  attendees: number
}

export interface Gap {
  start: string
  end: string
  minutes: number
}

export interface ChannelRate {
  channel: ContactChannel
  sent: number
  answered: number
}

export interface DayBudget {
  checksLeft: number
  deepLeft: number
  contactsLeft: number
}

export interface FloorStatus {
  start: boolean
  end: boolean
}

/** Everything the assistant can sense right now. */
export interface Situation {
  at?: string | null
  local: string
  desk: DeskSeen
  remoteSeen?: string | null
  voiceOpen: boolean
  phoneReady: boolean
  inEvent?: EventLine | null
  nextEvent?: EventLine | null
  gaps: Gap[]
  today?: DayBounds | null
  usual?: Usual | null
  quietNow: boolean
  callsAllowedNow: boolean
  floor: FloorStatus
  contactsToday: number
  answeredToday: number
  lastContact?: Contact | null
  rates: ChannelRate[]
  budget: DayBudget
  paused: boolean
}

/** The picture note, as shown. */
export interface PictureView {
  noteId: string
  title: string
  markdown: string
  updatedAt: string
}

/**
 * `assistantDay`: the assistant's day in one read -- the priorities and pauses
 * About you draws, the picture What it remembers draws, and today's contacts,
 * its next look and what it senses, which What it did draws.
 */
export interface AssistantDay {
  /** Whether it is proactive at all: the assistant on, and dreaming. */
  on: boolean
  stated: StatedPriorities
  priorities: CurrentPriorities
  pauses: Pause[]
  picture?: PictureView | null
  /** Today's and yesterday's, newest first. */
  contacts: Contact[]
  nextWake?: NextWake | null
  /** Newest first. */
  days: DayBounds[]
  usual?: Usual | null
  situation: Situation
  /** The nightly dream, whose daytime run "think now" queues. */
  routineId?: string | null
  thread?: string | null
}
