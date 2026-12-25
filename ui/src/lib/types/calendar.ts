import type { AccountId, AreaId, CalendarId, EventId } from './ids'

// ── The calendar domain ──────────────────────────────────────────────────
//
// Mirrors `jatayu-core`'s `calendar` module. Two records only, because
// most of a calendar already existed: time you schedule for yourself is a
// `TimeBlock` (above), and what the calendar adds is other people's
// calendars — a subscription, and the events read out of it.

export type CalendarProvider = 'google' | 'outlook' | 'apple' | 'other'

/** Which protocol an account calendar is read over -- see `accountcal`. */
export type AccountCalendarSource = 'calDav' | 'google' | 'graph'

/** Where a calendar's events come from. */
export type CalendarOrigin =
  | { type: 'url'; url: string }
  | { type: 'file'; label: string }
  | {
      type: 'account'
      accountId: AccountId
      remoteId: string
      remoteName: string
      source: AccountCalendarSource
    }
  /** One of a phone's own calendars, which only that phone can read. */
  | { type: 'device'; device: string; remoteId: string; account: string }

export interface Calendar {
  id: CalendarId
  name: string
  /** `#rrggbb`; every event on this calendar is drawn in it. */
  color: string
  origin: CalendarOrigin
  provider: CalendarProvider
  /** Drawn on the grid. Hiding is a view setting, not an unsubscribe. */
  visible: boolean
  /** Minutes between refetches; 0 means manual only. */
  refreshMinutes: number
  lastSyncedAt?: string | null
  /** Why the last refresh failed. Shown beside the calendar, never as a dialog. */
  lastError?: string | null
  /**
   * Which area this feed serves. An area rather than a purpose: a work
   * calendar is work, and its forty meetings are not each yours to file.
   */
  areaId?: AreaId | null
  /**
   * Where new events go when nobody names a calendar. At most one calendar
   * has it; none means this computer's own time blocks. Moved only by
   * `set_default_calendar` -- `save_calendar` keeps whatever is stored.
   */
  isDefault: boolean
  /**
   * Set on the default calendar when this computer is switched off as a
   * calendar: new events go there and never to this computer's own time.
   * Moves with the default; only `setThisComputer` sets it.
   */
  thisComputerOff?: boolean
  /** The account's server will not let this account write to it. */
  readOnly: boolean
  createdAt: string
  updatedAt: string
}

/** One of a phone's calendars, as the phone app names it to
 *  `choose_phone_calendars`. */
export interface PhoneCalendar {
  remoteId: string
  name: string
  color?: string
  account?: string
}

/** One occurrence on a phone's calendar, as the phone app sends it with
 *  `record_phone_events`. Mirrors `jatayu-service`'s `phonecal`. */
export interface PhoneEvent {
  uid: string
  title?: string
  notes?: string
  location?: string
  url?: string
  start: string
  end: string
  /** An IANA zone, or empty for the vault's own. */
  tz?: string
  /** The first and last day of an all-day event. */
  allDay?: [string, string] | null
  status?: EventStatus
  busy?: boolean
  organizer?: string
  guests?: { name?: string; email?: string; response?: AttendeeResponse | null }[]
  /** Seconds from the start; negative is before. */
  alerts?: number[]
}

/** Whether a new event can go on a calendar, and if not, why not. */
export type CalendarAccess = 'writable' | 'readOnly' | 'needsSignIn'

/** A calendar plus how many events are held for it. */
export interface CalendarInfo extends Calendar {
  events: number
  access: CalendarAccess
}

/** One calendar an account offers, before anyone subscribes to it. */
export interface RemoteCalendar {
  remoteId: string
  name: string
  color?: string | null
  source: AccountCalendarSource
  /** Whether this account may put events on it. */
  writable: boolean
}

/** A remote calendar, and whether this vault already subscribes to it. */
export interface RemoteCalendarInfo extends RemoteCalendar {
  subscribed: boolean
  calendarId?: CalendarId | null
}

export type EventStatus = 'confirmed' | 'tentative' | 'cancelled'

/** How often a repeat comes round. Mirrors `jatayu-core`'s `recurrence`. */
export type Frequency = 'daily' | 'weekly' | 'monthly' | 'yearly'

/**
 * A day a repeat falls on, spelled out. Not `Weekday`, which is a routine's
 * three-letter `'mon'`: the two cross different wires and say so.
 */
export type RecurrenceDay =
  'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday' | 'sunday'

/**
 * How an event repeats:
 *
 *   daily                                   every N days
 *   weekly + weekdays                       every N weeks on these days (none: the start's day)
 *   monthly                                 every N months on the start's date
 *   monthly + weekOfMonth + one weekday     "the second Tuesday", -1 for "the last"
 *   yearly                                  every N years on the start's date
 *
 * Ended by at most one of `count` and `until`; neither is forever.
 */
export interface Recurrence {
  frequency: Frequency
  interval: number
  weekdays?: RecurrenceDay[]
  weekOfMonth?: number | null
  count?: number | null
  /** `YYYY-MM-DD`, inclusive, in the event's own zone. */
  until?: string | null
}

/** Where a guest's answer to an invitation stands. */
export type AttendeeResponse = 'accepted' | 'tentative' | 'declined' | 'needsAction'

/** One guest, by address. `response` is read, never written. */
export interface Attendee {
  email: string
  name: string
  response?: AttendeeResponse | null
}

/**
 * An event as somebody means it to be: what to put on an account's calendar,
 * or what to change one to. All-day runs midnight to midnight in `tz`.
 */
export interface EventDraft {
  title: string
  description: string
  location: string
  /** RFC 3339 instants. */
  start: string
  end: string
  allDay: boolean
  /** IANA zone the times are meant in -- what a repeat is anchored to. */
  tz: string
  attendees: Attendee[]
  recurrence?: Recurrence | null
}

/** Which part of a repeating event a change or a deletion means. */
export type EventScope = 'occurrence' | 'series'

/** An account calendar's event, read fresh from its server to be changed. */
export interface EditableEvent {
  eventId: EventId
  calendarId: CalendarId
  /** This occurrence, with the series' rule in `recurrence` when it repeats. */
  draft: EventDraft
  /** Part of a series: a change or a deletion must say which `EventScope`. */
  recurring: boolean
  /** The series repeats in a way `Recurrence` cannot hold; its rule is read-only here. */
  customRecurrence: boolean
  /** This account organised it (or nobody did): only then may it be changed here. */
  own: boolean
  organizer: string
}

/**
 * One occurrence on a subscribed or account calendar. Never edited in
 * place: a change to an account calendar's event goes to its server, and
 * the calendar's sync brings it back.
 */
export interface CalendarEvent {
  id: EventId
  calendarId: CalendarId
  /** The publisher's UID, plus this occurrence's start. */
  uid: string
  title: string
  description: string
  location: string
  /** RFC 3339 instants. */
  start: string
  end: string
  /** First and last day covered, `YYYY-MM-DD`, in `tz`. */
  localDate: string
  endDate: string
  tz: string
  allDay: boolean
  status: EventStatus
  organizer: string
  /** Everybody else invited, as the feed gives them: a name, or an address. */
  attendees?: string[]
  /** The same people by address, with their answer; rooms left out. */
  guests?: Attendee[]
  url: string
  /** False for a "free" or cancelled event, which should not read as a clash. */
  busy: boolean
  /**
   * Whether this account organised it, as its sync was told; absent where
   * the source does not say. Somebody else's is not offered as movable.
   */
  own?: boolean | null
  /**
   * Minutes before the start the calendar itself asks to be told, largest
   * first (negative: during an all-day event's day). Absent when it said
   * nothing; empty when it said "no alert". See `EventReminders`.
   */
  alerts?: number[] | null
  updatedAt: string
}

export interface EventQuery {
  /** Any day covered on or after this. An overlap test, not a start bound. */
  from?: string | null
  to?: string | null
  calendarId?: CalendarId | null
  /** Only calendars left ticked in the sidebar. */
  visibleOnly?: boolean
  text?: string
  limit?: number | null
}

/** What one refresh did. */
export interface SyncReport {
  calendarId?: CalendarId | null
  events: number
  /** Occurrences the feed described that fell outside the synced window. */
  skipped: number
  /** The name the publisher gives the calendar, if it offered one. */
  feedName?: string | null
  /** Whether an account calendar's server said, in passing, it can be written. */
  writable?: boolean | null
}

/** A provider, and where in that product the secret address is found. */
export interface ProviderInfo {
  id: CalendarProvider
  label: string
  hint: string
}
