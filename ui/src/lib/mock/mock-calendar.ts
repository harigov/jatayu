// Calendars and their events, with the series an account calendar is written
// as. The records other parts of the mock read too are in `mock-db.ts`.

import type {
  Calendar,
  CalendarAccess,
  CalendarEvent,
  CalendarInfo,
  EditableEvent,
  EventDraft,
  EventScope,
  MeetingActivity,
  PhoneCalendar,
  PhoneEvent,
  EventQuery,
  ProviderInfo,
  RemoteCalendarInfo,
  SyncReport,
} from '../types'
import { VaultError } from '../types'
import { DEFAULT_COLORS } from '../colors'
import { addDays, isoDate } from '../time'
import { expandDays, weekdayOf } from '../calendar/recurrence'
import { str, calendars, accounts, events, MOCK_SERIES_DAYS } from './mock-db'
import { mockPhoneCalendars } from './mock-phone'

/** The phone the mock plays, as the vault files what it sent. */
const MOCK_PHONE = 'mock-phone'

/** This phone's calendars and no others, as `choose_phone_calendars` keeps them. */
function choosePhoneCalendars(chosen: PhoneCalendar[]): Calendar[] {
  const mine = (c: Calendar) => c.origin.type === 'device' && c.origin.device === MOCK_PHONE
  const remote = (c: Calendar) => (c.origin.type === 'device' ? c.origin.remoteId : '')
  for (let i = calendars.length - 1; i >= 0; i--) {
    const c = calendars[i]!
    if (!mine(c) || chosen.some((p) => p.remoteId === remote(c))) continue
    calendars.splice(i, 1)
    for (let j = events.length - 1; j >= 0; j--) {
      if (events[j]!.calendarId === c.id) events.splice(j, 1)
    }
  }
  const at = new Date().toISOString()
  return chosen.map((p) => {
    const held = calendars.find((c) => mine(c) && remote(c) === p.remoteId)
    if (held) return held
    const account = p.account ?? ''
    const made: CalendarInfo = {
      id: `c-phone-${p.remoteId}`,
      name: p.name,
      color: p.color || DEFAULT_COLORS[calendars.length % DEFAULT_COLORS.length]!,
      origin: { type: 'device', device: MOCK_PHONE, remoteId: p.remoteId, account },
      provider: /icloud|iphone/i.test(account)
        ? 'apple'
        : /gmail|google/i.test(account)
          ? 'google'
          : /exchange|outlook/i.test(account)
            ? 'outlook'
            : 'other',
      visible: true,
      refreshMinutes: 0,
      lastSyncedAt: at,
      isDefault: false,
      readOnly: false,
      createdAt: at,
      updatedAt: at,
      events: 0,
      access: 'readOnly',
    }
    calendars.push(made)
    return made
  })
}

mockPhoneCalendars({
  held: () =>
    calendars.flatMap((c) =>
      c.origin.type === 'device' && c.origin.device === MOCK_PHONE ? [c.origin.remoteId] : [],
    ),
  choose: (chosen) => {
    choosePhoneCalendars(chosen.map((c) => ({ ...c, remoteId: c.id })))
  },
})

/**
 * Scopes that let an account write to its calendars -- mirrors
 * `Account::can_write_calendars` in `jatayu-core`. An OAuth account signed
 * in before calendar writing existed has only the read scope, and its
 * calendars answer `needsSignIn` until it signs in again.
 */
const CALENDAR_WRITE_SCOPES = [
  'https://www.googleapis.com/auth/calendar.events',
  'https://www.googleapis.com/auth/calendar',
  'Calendars.ReadWrite',
  'https://graph.microsoft.com/Calendars.ReadWrite',
]

/** Whether a new event can go on `c` -- `access_of` in the calendars domain. */
function mockCalendarAccess(c: Calendar): CalendarAccess {
  if (c.origin.type !== 'account' || c.readOnly) return 'readOnly'
  const accountId = c.origin.accountId
  const account = accounts.find((a) => a.id === accountId)
  if (!account) return 'readOnly'
  const needsScope = account.provider === 'google' || account.provider === 'microsoft'
  if (
    needsScope &&
    account.auth.type === 'oAuth' &&
    !account.auth.scopes.some((s) => CALENDAR_WRITE_SCOPES.includes(s))
  ) {
    return 'needsSignIn'
  }
  return 'writable'
}

/** A calendar as `list_calendars` answers it: counted, and with its access worked out. */
function calendarInfo(c: Calendar): CalendarInfo {
  return {
    ...c,
    events: events.filter((e) => e.calendarId === c.id).length,
    access: mockCalendarAccess(c),
  }
}

/**
 * Every calendar `acct-fastmail` offers over CalDAV, discovery-shaped --
 * what `list_account_calendars` answers with. `Home` is already subscribed
 * (it is `c-fastmail-home` above); `Work` is not, so the add-calendar
 * sheet's "From an account" tab has something left to offer.
 */
const fastmailRemoteCalendars: RemoteCalendarInfo[] = [
  {
    remoteId: '/dav/calendars/user/me@fastmail.com/home/',
    name: 'Home',
    color: '#9333ea',
    source: 'calDav',
    writable: true,
    subscribed: true,
    calendarId: 'c-fastmail-home',
  },
  {
    remoteId: '/dav/calendars/user/me@fastmail.com/work/',
    name: 'Work',
    color: '#0f766e',
    source: 'calDav',
    writable: true,
    subscribed: false,
    calendarId: null,
  },
]

/**
 * What `acct-google` offers: its own calendar, subscribed above as "Work",
 * and a family calendar somebody shared with it read-only -- the shape a
 * picker has to leave out of "where can a new event go".
 */
const googleRemoteCalendars: RemoteCalendarInfo[] = [
  {
    remoteId: 'primary',
    name: 'Work',
    color: '#c2410c',
    source: 'google',
    writable: true,
    subscribed: true,
    calendarId: 'c-google-work',
  },
  {
    remoteId: 'family0123@group.calendar.google.com',
    name: 'Family',
    color: '#15803d',
    source: 'google',
    writable: false,
    subscribed: false,
    calendarId: null,
  },
]

/** Each account's discoverable calendars, by account id. */
const remoteCalendarsOf: Record<string, RemoteCalendarInfo[]> = {
  'acct-fastmail': fastmailRemoteCalendars,
  'acct-google': googleRemoteCalendars,
}

// ── Writing to an account calendar ───────────────────────────────────────
//
// The real backend writes to Google, Graph or CalDAV and lets the calendar's
// sync bring the result back as occurrences. The mock has no server, so it
// writes the occurrences itself -- twelve weeks of them for a repeat, which
// is more than the grid shows at once -- and keeps what it was asked for
// beside them, because an occurrence row has no room for a guest's address,
// their answer or the rule, and `load_event` has to hand all three back.

/** What a series was written from, and whose it is. */
interface MockSeries {
  calendarId: string
  draft: EventDraft
  organizer: string
  /** This account organised it -- only then may it be changed. */
  own: boolean
}
const mockSeries = new Map<string, MockSeries>()
/** Which series each written occurrence belongs to, by event id. */
const seriesOfEvent = new Map<string, string>()
/** A change made to one occurrence alone, by event id. */
const occurrenceEdits = new Map<string, EventDraft>()
let mockSeriesCounter = 0
let mockEventCounter = 0

/** The fields of an occurrence that come from what was asked for. */
function eventFields(draft: EventDraft, start: Date, end: Date) {
  return {
    title: draft.title.trim(),
    description: draft.description,
    location: draft.location,
    start: start.toISOString(),
    end: end.toISOString(),
    localDate: isoDate(start),
    // An all-day event ends at the midnight after its last day.
    endDate: isoDate(draft.allDay ? new Date(end.getTime() - 1) : end),
    tz: draft.tz,
    allDay: draft.allDay,
    // As a feed gives them: a name where there is one, the address where not.
    attendees: draft.attendees.map((a) => a.name || a.email),
    updatedAt: new Date().toISOString(),
  }
}

/** Take a series off the calendar: its occurrences, and what it was written from. */
function dropMockSeries(key: string) {
  for (let i = events.length - 1; i >= 0; i--) {
    const id = events[i]!.id
    if (seriesOfEvent.get(id) !== key) continue
    events.splice(i, 1)
    seriesOfEvent.delete(id)
    occurrenceEdits.delete(id)
  }
  mockSeries.delete(key)
}

/** Write `series` out as occurrences, replacing whatever it had before. */
function writeMockSeries(key: string, series: MockSeries): CalendarEvent[] {
  dropMockSeries(key)
  mockSeries.set(key, series)
  const { draft } = series
  const first = new Date(draft.start)
  const length = Date.parse(draft.end) - first.getTime()
  const firstDay = isoDate(first)
  const days = draft.recurrence
    ? expandDays(draft.recurrence, firstDay, addDays(firstDay, MOCK_SERIES_DAYS), 200)
    : [firstDay]
  const written: CalendarEvent[] = []
  for (const d of days) {
    const [y = 1970, m = 1, dd = 1] = d.split('-').map(Number)
    // The same wall-clock time on each day, across a change of clocks.
    const start = new Date(first)
    start.setFullYear(y, m - 1, dd)
    const event: CalendarEvent = {
      id: `ev-w-${++mockEventCounter}`,
      calendarId: series.calendarId,
      uid: `${key}@${start.toISOString()}`,
      ...eventFields(draft, start, new Date(start.getTime() + length)),
      status: 'confirmed',
      organizer: series.organizer,
      url: '',
      busy: true,
      // As a sync records it: Google's `organizer.self` and the rest.
      own: series.own,
    }
    events.push(event)
    seriesOfEvent.set(event.id, key)
    written.push(event)
  }
  return written
}

/** An event the mock did not write, read back as the draft that would have made it. */
function draftOfEvent(e: CalendarEvent): EventDraft {
  return {
    title: e.title,
    description: e.description,
    location: e.location,
    start: e.start,
    end: e.end,
    allDay: e.allDay,
    tz: e.tz,
    attendees: (e.attendees ?? []).flatMap((raw) => {
      const angled = /^(.*?)\s*<([^<>]+)>$/.exec(raw.trim())
      if (angled) return [{ email: angled[2]!, name: angled[1]!.trim() }]
      return raw.includes('@') ? [{ email: raw.trim(), name: '' }] : []
    }),
    recurrence: null,
  }
}

/** The account calendar `id`, if a new event or a change may be written to it. */
function writableTarget(id: string): { calendar: CalendarInfo; address: string } {
  const calendar = calendars.find((c) => c.id === id)
  if (!calendar) throw new VaultError('not_found', `calendar ${id} not found`)
  const access = mockCalendarAccess(calendar)
  if (access === 'needsSignIn') {
    throw new VaultError('invalid', 'sign in to this account again to change its calendar')
  }
  if (access === 'readOnly' || calendar.origin.type !== 'account') {
    throw new VaultError('invalid', `“${calendar.name}” cannot be written to from here`)
  }
  const accountId = calendar.origin.accountId
  const address = accounts.find((a) => a.id === accountId)?.address ?? ''
  return { calendar, address }
}

/** What `EventDraft::validate` refuses, refused the same way. */
function checkMockDraft(draft: EventDraft) {
  if (!draft.title.trim()) throw new VaultError('invalid', 'an event needs a title')
  if (!draft.allDay && Date.parse(draft.end) <= Date.parse(draft.start)) {
    throw new VaultError('invalid', 'an event has to end after it starts')
  }
  for (const guest of draft.attendees) {
    if (!/^[^\s@]+@[^\s@]+$/.test(guest.email.trim())) {
      throw new VaultError(
        'invalid',
        `"${guest.email}" is not an email address a calendar can invite`,
      )
    }
  }
  if (draft.recurrence?.until && draft.recurrence.until < isoDate(new Date(draft.start))) {
    throw new VaultError('invalid', 'a repeat cannot end before the event first happens')
  }
  // A server that does not answer, on request: a title with "fail" in it is
  // refused, so the editor's inline error can be seen without a network.
  if (/\bfail\b/i.test(draft.title)) {
    throw new VaultError('network', 'Google Calendar did not answer. Nothing was saved.')
  }
}

// Google's "Work", seeded through the same writer `create_event` uses: a
// weekly sync with guests who have answered three different ways, a lunch
// with a place, and somebody else's meeting -- which the editor must refuse
// to change, and say why.
{
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone
  const draftAt = (
    daysAhead: number,
    hour: number,
    minute: number,
    minutes: number,
    fields: Partial<EventDraft>,
  ): EventDraft => {
    const start = new Date()
    start.setDate(start.getDate() + daysAhead)
    start.setHours(hour, minute, 0, 0)
    return {
      title: '',
      description: '',
      location: '',
      start: start.toISOString(),
      end: new Date(start.getTime() + minutes * 60_000).toISOString(),
      allDay: false,
      tz,
      attendees: [],
      recurrence: null,
      ...fields,
    }
  }
  const syncDay = new Date()
  syncDay.setDate(syncDay.getDate() - 14)
  writeMockSeries('mock-seed-sync', {
    calendarId: 'c-google-work',
    organizer: 'me@gmail.com',
    own: true,
    draft: draftAt(-14, 10, 0, 30, {
      title: 'Team sync',
      description: 'What moved, what is stuck, and who can help.',
      location: 'https://meet.google.com/abc-defg-hij',
      attendees: [
        { email: 'petra@example.com', name: 'Petra Raman', response: 'accepted' },
        { email: 'marcus.webb@example.com', name: 'Marcus Webb', response: 'tentative' },
        { email: 'nadia@example.com', name: 'Nadia Osei', response: 'declined' },
      ],
      recurrence: { frequency: 'weekly', interval: 1, weekdays: [weekdayOf(isoDate(syncDay))] },
    }),
  })
  writeMockSeries('mock-seed-lunch', {
    calendarId: 'c-google-work',
    organizer: 'me@gmail.com',
    own: true,
    draft: draftAt(2, 12, 30, 60, {
      title: 'Lunch with Ana',
      location: 'Café Rosa',
      attendees: [{ email: 'ana@example.com', name: 'Ana Ferreira', response: 'accepted' }],
    }),
  })
  writeMockSeries('mock-seed-review', {
    calendarId: 'c-google-work',
    organizer: 'Petra Raman',
    own: false,
    draft: draftAt(1, 15, 0, 60, {
      title: 'Quarterly review',
      description: 'Numbers first, then the plan for next quarter.',
      attendees: [
        { email: 'petra@example.com', name: 'Petra Raman', response: 'accepted' },
        { email: 'me@gmail.com', name: '', response: 'needsAction' },
      ],
    }),
  })
}

/**
 * `meeting_activity`, over the mock calendar: the rules
 * `jatayu_core::insights` counts by -- busy, timed events on visible
 * calendars, duplicates once, overlaps once, you left out of the people, a
 * meeting of more than eight other people left out of them too.
 */
function mockMeetingActivity(from: string, to: string): MeetingActivity {
  const start = new Date(`${from}T00:00:00`).getTime()
  const endDay = new Date(`${to}T00:00:00`)
  endDay.setDate(endDay.getDate() + 1)
  const end = endDay.getTime()
  const visible = new Set(calendars.filter((c) => c.visible).map((c) => c.id))
  const me = new Set(['me@gmail.com', 'me@fastmail.com', 'me', 'sam weatherby'])
  const seen = new Set<string>()
  const slots = events
    .filter((e) => !e.allDay && e.busy && e.status !== 'cancelled' && visible.has(e.calendarId))
    .map((e) => ({
      e,
      from: Math.max(start, Date.parse(e.start)),
      to: Math.min(end, Date.parse(e.end)),
    }))
    .filter((s) => s.from < s.to)
    .sort((a, b) => a.from - b.from)
    .filter((s) => {
      const key = `${s.e.title.trim().toLowerCase()}|${s.e.start}|${s.e.end}`
      if (seen.has(key)) return false
      seen.add(key)
      return true
    })

  const days = new Map<string, { events: number; spans: [number, number][] }>()
  for (let d = from; d <= to; d = addDays(d, 1)) days.set(d, { events: 0, spans: [] })
  for (const s of slots) {
    const d = days.get(isoDate(new Date(s.from)))
    if (!d) continue
    d.events += 1
    d.spans.push([s.from, s.to])
  }
  let total = 0
  const dayRows = [...days].map(([date, d]) => {
    let ms = 0
    let open: [number, number] | null = null
    for (const [a, b] of d.spans.sort((x, y) => x[0] - y[0])) {
      if (open && a <= open[1]) open[1] = Math.max(open[1], b)
      else {
        if (open) ms += open[1] - open[0]
        open = [a, b]
      }
    }
    if (open) ms += open[1] - open[0]
    total += ms
    return { date, events: d.events, minutes: Math.floor(ms / 60_000) }
  })

  // A name seen beside exactly one address is that address -- the organizer
  // the feed named only by name is the same Petra as the attendee with one.
  const parse = (raw: string) => {
    const m = /^\s*"?([^"<]*?)"?\s*<([^>]+)>\s*$/.exec(raw)
    return {
      name: (m ? m[1]! : raw.includes('@') ? '' : raw).trim(),
      email: (m ? m[2]! : raw.includes('@') ? raw : '').trim().toLowerCase(),
    }
  }
  const addressesOf = new Map<string, Set<string>>()
  for (const s of slots) {
    for (const raw of [s.e.organizer, ...(s.e.attendees ?? [])]) {
      const { name, email } = parse(raw)
      if (!name || !email) continue
      const set = addressesOf.get(name.toLowerCase()) ?? new Set()
      set.add(email)
      addressesOf.set(name.toLowerCase(), set)
    }
  }

  const titles = new Map<string, MeetingActivity['titles'][number]>()
  const people = new Map<string, MeetingActivity['people'][number]>()
  let crowded = 0
  for (const s of slots) {
    const minutes = Math.floor((s.to - s.from) / 60_000)
    const key = s.e.title.trim().toLowerCase()
    const t = titles.get(key) ?? { title: '', calendarId: s.e.calendarId, events: 0, minutes: 0 }
    t.title = s.e.title.trim()
    t.events += 1
    t.minutes += minutes
    titles.set(key, t)

    const here = new Map<string, { name: string; email?: string }>()
    for (const raw of [s.e.organizer, ...(s.e.attendees ?? [])]) {
      const { name } = parse(raw)
      let { email } = parse(raw)
      if (!name && !email) continue
      if (me.has(email) || me.has(name.toLowerCase())) continue
      const known = addressesOf.get(name.toLowerCase())
      if (!email && known?.size === 1) email = [...known][0]!
      const key = email || name.toLowerCase()
      here.set(key, {
        name: name || here.get(key)?.name || email,
        email: email || undefined,
      })
    }
    if (here.size === 0) continue
    if (here.size > 8) {
      crowded += 1
      continue
    }
    for (const [k, p] of here) {
      const row = people.get(k) ?? { ...p, meetings: 0, minutes: 0 }
      row.meetings += 1
      row.minutes += minutes
      people.set(k, row)
    }
  }

  return {
    events: slots.length,
    minutes: Math.floor(total / 60_000),
    days: dayRows,
    titles: [...titles.values()].sort((a, b) => b.minutes - a.minutes || b.events - a.events),
    people: [...people.values()].sort((a, b) => b.minutes - a.minutes || b.meetings - a.meetings),
    crowded,
  }
}

export const MOCK_CALENDAR_COMMANDS: ReadonlySet<string> = new Set([
  'list_calendars',
  'save_calendar',
  'set_default_calendar',
  'set_this_computer',
  'create_event',
  'load_event',
  'update_event',
  'delete_event',
  'delete_calendar',
  'list_events',
  'meeting_activity',
  'get_event',
  'subscribe_calendar',
  'import_calendar',
  'sync_calendar',
  'sync_due_calendars',
  'calendar_providers',
  'list_account_calendars',
  'subscribe_account_calendar',
  'choose_phone_calendars',
  'record_phone_events',
])

/** Answers the commands above, as the service would. */
export function mockCalendar(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    // ── The calendar domain ──────────────────────────────────────────

    case 'list_calendars':
      return calendars.map(calendarInfo)

    case 'save_calendar': {
      const c = args.calendar as Calendar
      const i = calendars.findIndex((x) => x.id === c.id)
      // The default and the read-only flag are the backend's to keep:
      // `set_default_calendar` and discovery move them, a save does not.
      const kept = calendars[i]
      const withCount = calendarInfo({
        ...c,
        isDefault: kept?.isDefault ?? false,
        thisComputerOff: kept?.thisComputerOff ?? false,
        readOnly: kept?.readOnly ?? false,
      })
      if (i >= 0) calendars[i] = withCount
      else calendars.push(withCount)
      return undefined
    }

    case 'set_default_calendar': {
      const id = (args.id as string | null | undefined) ?? null
      if (id !== null) {
        const chosen = calendars.find((c) => c.id === id)
        if (!chosen) throw new VaultError('not_found', `calendar ${id} not found`)
        if (mockCalendarAccess(chosen) !== 'writable') {
          throw new VaultError(
            'invalid',
            'new events can only go to a calendar this account can write to',
          )
        }
      }
      const off = calendars.some((c) => c.isDefault && c.thisComputerOff)
      if (off && id === null) {
        throw new VaultError(
          'invalid',
          'this computer is switched off as a calendar, so new events cannot go to it; switch it back on first',
        )
      }
      for (const c of calendars) {
        c.isDefault = c.id === id
        c.thisComputerOff = off && c.id === id
      }
      return undefined
    }

    case 'set_this_computer': {
      const on = !!args.on
      const target = calendars.find((c) => c.isDefault && mockCalendarAccess(c) === 'writable')
      if (!on && !target) {
        throw new VaultError(
          'invalid',
          "this computer can only be switched off as a calendar while new events go to one of an account's calendars: choose that first",
        )
      }
      for (const c of calendars) c.thisComputerOff = !on && c.id === target?.id
      return undefined
    }

    case 'create_event': {
      const { calendar, address } = writableTarget(str(args.calendarId))
      const draft = structuredClone(args.draft as EventDraft)
      checkMockDraft(draft)
      const written = writeMockSeries(`mock-series-${++mockSeriesCounter}`, {
        calendarId: calendar.id,
        draft,
        organizer: address,
        own: true,
      })
      return written[0] ? structuredClone(written[0]) : null
    }

    case 'load_event': {
      const event = events.find((e) => e.id === args.id)
      if (!event) throw new VaultError('not_found', `event ${str(args.id)} not found`)
      const { address } = writableTarget(event.calendarId)
      const key = seriesOfEvent.get(event.id)
      const series = key ? mockSeries.get(key) : undefined
      const base = occurrenceEdits.get(event.id) ?? series?.draft ?? draftOfEvent(event)
      const rule = series?.draft.recurrence ?? null
      return {
        eventId: event.id,
        calendarId: event.calendarId,
        draft: { ...structuredClone(base), start: event.start, end: event.end, recurrence: rule },
        recurring: !!rule,
        customRecurrence: false,
        own: series ? series.own : !event.organizer || event.organizer === address,
        organizer: series?.organizer ?? event.organizer,
      } satisfies EditableEvent
    }

    case 'update_event': {
      const event = events.find((e) => e.id === args.id)
      if (!event) throw new VaultError('not_found', `event ${str(args.id)} not found`)
      const { address } = writableTarget(event.calendarId)
      const draft = structuredClone(args.draft as EventDraft)
      checkMockDraft(draft)
      const scope = (args.scope as EventScope | undefined) ?? 'occurrence'
      const key = seriesOfEvent.get(event.id)
      const series = key ? mockSeries.get(key) : undefined
      if (!key || !series) {
        // One the mock was seeded with rather than wrote: adopted as a
        // series of its own, so the next load reads back what this said.
        events.splice(events.indexOf(event), 1)
        writeMockSeries(`mock-series-${++mockSeriesCounter}`, {
          calendarId: event.calendarId,
          draft,
          organizer: event.organizer || address,
          own: true,
        })
        return undefined
      }
      if (scope === 'series' || !series.draft.recurrence) {
        // The whole series, moved the way this occurrence was: as many days
        // on, at its new clock time and length -- `draft_for_series` in the
        // service, so a weekly Tuesday dragged to Thursday starts a Thursday.
        const length = Date.parse(draft.end) - Date.parse(draft.start)
        const start = new Date(series.draft.recurrence ? series.draft.start : draft.start)
        if (series.draft.recurrence) {
          const moved = new Date(draft.start)
          const was = new Date(event.start)
          const days = Math.round(
            (Date.UTC(moved.getFullYear(), moved.getMonth(), moved.getDate()) -
              Date.UTC(was.getFullYear(), was.getMonth(), was.getDate())) /
              86_400_000,
          )
          start.setDate(start.getDate() + days)
          start.setHours(moved.getHours(), moved.getMinutes(), 0, 0)
        }
        writeMockSeries(key, {
          ...series,
          draft: {
            ...draft,
            start: start.toISOString(),
            end: new Date(start.getTime() + length).toISOString(),
          },
        })
      } else {
        Object.assign(event, eventFields(draft, new Date(draft.start), new Date(draft.end)))
        occurrenceEdits.set(event.id, draft)
      }
      return undefined
    }

    case 'delete_event': {
      const event = events.find((e) => e.id === args.id)
      if (!event) throw new VaultError('not_found', `event ${str(args.id)} not found`)
      writableTarget(event.calendarId)
      const key = seriesOfEvent.get(event.id)
      if (key && args.scope === 'series') {
        dropMockSeries(key)
      } else {
        events.splice(events.indexOf(event), 1)
        seriesOfEvent.delete(event.id)
        occurrenceEdits.delete(event.id)
      }
      return undefined
    }

    case 'delete_calendar': {
      const id = args.id as string
      const i = calendars.findIndex((c) => c.id === id)
      if (i >= 0) calendars.splice(i, 1)
      for (const [key, series] of mockSeries) {
        if (series.calendarId === id) dropMockSeries(key)
      }
      for (let j = events.length - 1; j >= 0; j--) {
        if (events[j]!.calendarId === id) events.splice(j, 1)
      }
      return undefined
    }

    case 'list_events': {
      const q = (args.query ?? {}) as EventQuery
      const visible = new Set(calendars.filter((c) => c.visible).map((c) => c.id))
      return events
        .filter((e) => {
          // The same overlap test the SQL does: any day the event covers.
          if (q.from && e.endDate < q.from) return false
          if (q.to && e.localDate > q.to) return false
          if (q.calendarId && e.calendarId !== q.calendarId) return false
          if (q.visibleOnly && !visible.has(e.calendarId)) return false
          if (q.text?.trim()) {
            const hay = `${e.title}\n${e.description}\n${e.location}`.toLowerCase()
            if (!hay.includes(q.text.trim().toLowerCase())) return false
          }
          return true
        })
        .sort((a, b) => Number(b.allDay) - Number(a.allDay) || a.start.localeCompare(b.start))
        .slice(0, q.limit ?? undefined)
    }

    case 'meeting_activity':
      return mockMeetingActivity(str(args.from), str(args.to))

    case 'get_event': {
      const e = events.find((x) => x.id === args.id)
      if (!e) throw new VaultError('not_found', `event ${str(args.id)} not found`)
      return e
    }

    case 'subscribe_calendar':
    case 'import_calendar': {
      // No network here, obviously. What the mock does provide is the two
      // shapes the interface has to handle -- a subscription that works and
      // one that does not -- so both paths through the sheet are reachable
      // without a server to point at.
      const address = str(args.url) || str(args.label)
      if (/fail|nope|localhost/i.test(address)) {
        throw new VaultError(
          'network',
          'there is no calendar at that address any more. It may have been revoked.',
        )
      }
      const added: CalendarInfo = {
        id: `c-${Math.random().toString(36).slice(2, 8)}`,
        name: str(args.name).trim() || 'Subscribed calendar',
        color: str(args.color, '#4338ca'),
        origin:
          cmd === 'import_calendar'
            ? { type: 'file', label: str(args.label, 'calendar.ics') }
            : { type: 'url', url: address },
        provider: /google/i.test(address)
          ? 'google'
          : /outlook|office/i.test(address)
            ? 'outlook'
            : /icloud/i.test(address)
              ? 'apple'
              : 'other',
        visible: true,
        refreshMinutes: cmd === 'import_calendar' ? 0 : 60,
        lastSyncedAt: new Date().toISOString(),
        isDefault: false,
        readOnly: false,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
        events: 0,
        access: 'readOnly',
      }
      calendars.push(added)
      return added
    }

    case 'sync_calendar':
    case 'sync_due_calendars': {
      // One calendar by id when one was named -- an account's as well as a
      // feed's -- or every feed on the timer.
      const named = cmd === 'sync_calendar' ? str(args.id) : ''
      const reports: SyncReport[] = calendars
        .filter((c) => (named ? c.id === named : c.origin.type === 'url') && !c.lastError)
        .map((c) => ({
          calendarId: c.id,
          events: events.filter((e) => e.calendarId === c.id).length,
          skipped: 0,
        }))
      return cmd === 'sync_calendar' ? (reports[0] ?? { events: 0, skipped: 0 }) : reports
    }

    case 'choose_phone_calendars':
      return choosePhoneCalendars((args.calendars ?? []) as PhoneCalendar[])
    case 'record_phone_events': {
      const held = calendars.find(
        (c) => c.origin.type === 'device' && c.origin.remoteId === args.remoteId,
      )
      if (!held) throw new VaultError('not_found', 'that calendar isn’t in Jatayu any more')
      return {
        calendarId: held.id,
        events: ((args.events ?? []) as PhoneEvent[]).length,
        skipped: 0,
      } satisfies SyncReport
    }

    case 'calendar_providers':
      return [
        {
          id: 'google',
          label: 'Google Calendar',
          hint: 'Settings \u2192 your calendar \u2192 Integrate calendar \u2192 Secret address in iCal format.',
        },
        {
          id: 'outlook',
          label: 'Outlook',
          hint: 'Settings \u2192 Calendar \u2192 Shared calendars \u2192 Publish a calendar, then copy the ICS link.',
        },
        {
          id: 'apple',
          label: 'Apple Calendar',
          hint: 'iCloud.com \u2192 Calendar \u2192 the share icon beside a calendar \u2192 Public Calendar, then copy the link.',
        },
        {
          id: 'other',
          label: 'Another calendar',
          hint: 'Any address publishing an iCalendar (.ics) feed \u2014 a team calendar, a fixture list, your country\u2019s public holidays.',
        },
      ] satisfies ProviderInfo[]

    case 'list_account_calendars': {
      const accountId = str(args.account)
      // An account with calendar switched off, or one the mock never seeded,
      // offers nothing to discover -- the same honest answer
      // `accountcal::discover` gives for an account whose calendar is off.
      return remoteCalendarsOf[accountId] ?? []
    }

    case 'subscribe_account_calendar': {
      const accountId = str(args.account)
      const remoteId = str(args.remoteId)
      const remote = (remoteCalendarsOf[accountId] ?? []).find((r) => r.remoteId === remoteId)
      if (!remote) throw new VaultError('not_found', 'that calendar is no longer offered')
      const added: CalendarInfo = {
        id: `c-${Math.random().toString(36).slice(2, 8)}`,
        name: remote.name,
        color: remote.color ?? DEFAULT_COLORS[calendars.length % DEFAULT_COLORS.length]!,
        origin: {
          type: 'account',
          accountId,
          remoteId: remote.remoteId,
          remoteName: remote.name,
          source: remote.source,
        },
        provider:
          remote.source === 'google' ? 'google' : remote.source === 'graph' ? 'outlook' : 'other',
        visible: true,
        refreshMinutes: 60,
        lastSyncedAt: new Date().toISOString(),
        isDefault: false,
        // What discovery said: a calendar shared without edit rights stays
        // read-only however the account is signed in.
        readOnly: !remote.writable,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
        events: 0,
        access: 'readOnly',
      }
      added.access = mockCalendarAccess(added)
      calendars.push(added)
      remote.subscribed = true
      remote.calendarId = added.id
      return added
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
