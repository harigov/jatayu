import { call } from './transport'
import type {
  AccountId,
  Calendar,
  CalendarId,
  EventDraft,
  EventId,
  EventQuery,
  EventScope,
} from '../types'

export const calendarApi = {
  // ── The calendar domain ────────────────────────────────────────────
  //
  // Subscribed calendars and their events, and the two ways an appointment
  // of your own is written. On this computer it is a time block, through
  // the task commands above. On an account's calendar -- Google, Microsoft,
  // a CalDAV server -- it is written to that server by `createEvent` and its
  // siblings below, and comes back the way every other event does: through
  // the calendar's own sync. Nothing here edits a stored event in place;
  // the server's copy is the event, and this vault's is a reading of it.

  calendars: () => call('listCalendars', {}),
  saveCalendar: (calendar: Calendar) => call('saveCalendar', { calendar }),
  /** Unsubscribe: the calendar and every event that came from it. */
  deleteCalendar: (id: CalendarId) => call('deleteCalendar', { id }),

  /**
   * Subscribe to a feed and fetch it once.
   *
   * One call rather than save-then-fetch, because the two are not
   * independent: if the address turns out not to be a calendar, the honest
   * outcome is that nothing was added.
   */
  subscribeCalendar: (opts: { name: string; url: string; color: string }) =>
    call('subscribeCalendar', opts),

  /** Add a calendar from a `.ics` file the browser read for us. */
  importCalendar: (opts: { name: string; label: string; color: string; ics: string }) =>
    call('importCalendar', opts),

  /** Refetch one feed and replace its events with what comes back. */
  syncCalendar: (id: CalendarId) => call('syncCalendar', { id }),
  /** Refetch every feed whose interval has elapsed. `force` ignores it. */
  syncDueCalendars: (force: boolean) => call('syncDueCalendars', { force }),

  events: (query: EventQuery) => call('listEvents', { query }),
  event: (id: EventId) => call('getEvent', { id }),

  /**
   * Where new events go when nobody names a calendar: one of an account's
   * writable calendars, or `null` for this computer's own time blocks.
   * `saveCalendar` keeps whatever is stored for this, so it is moved only
   * here -- and the list has to be read again afterwards to see it moved.
   */
  setDefaultCalendar: (id: CalendarId | null) => call('setDefaultCalendar', { id }),
  setThisComputer: (on: boolean) => call('setThisComputer', { on }),
  /**
   * Put a new event on an account's calendar. A network call, and one that
   * sends invitations when the draft has guests. Answers the event as the
   * calendar's sync brought it back, or `null` when the server took it and
   * the sync has not caught up yet -- a refresh a moment later finds it.
   */
  createEvent: (calendarId: CalendarId, draft: EventDraft) =>
    call('createEvent', { calendarId, draft }),
  /**
   * An account calendar's event read fresh from its server, ready to be
   * changed: the full description, guests by address and answer, and the
   * series' rule. What the stored copy holds is a reading for the grid and
   * is not enough to write back from.
   */
  loadEvent: (id: EventId) => call('loadEvent', { id }),
  /** Change one occurrence, or the whole series. The calendar syncs afterwards. */
  updateEvent: (id: EventId, draft: EventDraft, scope: EventScope) =>
    call('updateEvent', { id, draft, scope }),
  /** Delete one occurrence, or the whole series. Guests are sent a cancellation. */
  deleteEvent: (id: EventId, scope: EventScope) => call('deleteEvent', { id, scope }),

  /** The providers the add sheet offers, with where to find each address. */
  calendarProviders: () => call('calendarProviders', {}),

  /**
   * The calendars `account` offers, marking which ones this vault already
   * subscribes to. What "From an account" in the add-calendar sheet, and
   * the calendar list in Settings → Accounts, both read.
   */
  listAccountCalendars: (account: AccountId) => call('listAccountCalendars', { account }),
  /** Subscribe to one of an account's own calendars and fetch it once. */
  subscribeAccountCalendar: (account: AccountId, remoteId: string) =>
    call('subscribeAccountCalendar', { account, remoteId }),
}
