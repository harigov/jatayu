// Who is at an event, as people with an address to write to.
//
// An event carries its people in two shapes: `attendees`, the strings the
// calendar gave ("Ann Lee <ann@x.com>", "mailto:ann@x.com", an address, or
// only a name), and `guests`, the same people by address with their answer,
// which the list view does not always have. Both are read, with the
// organiser, and each person comes out once. `parseAttendee` is the reading
// the rest of the interface uses for such strings.
//
// Pure, so that a test can load it without the interface behind it
// (`scripts/guests.test.mjs`).

import { parseAttendee } from '../todo/taskperson'
import type { Attendee } from '../types'

export interface Guest {
  /** What to call them; their address when nothing better is known. */
  name: string
  /** Lower-case. */
  email: string
}

/** The parts of an event, or of its reference in a meeting, that name people. */
export interface EventPeople {
  organizer?: string
  attendees?: string[]
  guests?: Attendee[]
}

/**
 * A room, or a calendar itself, is not somebody to write to: Google gives both
 * an address of their own, and names a shared calendar as the organiser of
 * every event on it.
 */
function isResource(email: string): boolean {
  return email.endsWith('calendar.google.com')
}

/**
 * The people at an event who can be written to: everybody with an address,
 * once, in the order the event lists them with the organiser first. Left out
 * are the person themself (`own`, lower-case addresses), rooms, and anybody
 * the event says declined.
 */
export function guestsWithAddress(event: EventPeople, own: Iterable<string> = []): Guest[] {
  const mine = new Set([...own].map((a) => a.toLowerCase()))
  const declined = new Set(
    (event.guests ?? [])
      .filter((g) => g.response === 'declined')
      .map((g) => g.email.trim().toLowerCase()),
  )

  const found = new Map<string, Guest>()
  const add = (name: string | undefined, address: string | undefined) => {
    const email = address?.trim().toLowerCase()
    if (!email || !email.includes('@')) return
    if (mine.has(email) || declined.has(email) || isResource(email)) return
    const known = found.get(email)
    if (known) {
      // The first sighting may have had only the address.
      if (known.name === email && name) known.name = name
      return
    }
    found.set(email, { name: name || email, email })
  }

  if (event.organizer) {
    const { name, email } = parseAttendee(event.organizer)
    add(name, email)
  }
  for (const raw of event.attendees ?? []) {
    const { name, email } = parseAttendee(raw)
    add(name, email)
  }
  for (const g of event.guests ?? []) add(g.name.trim() || undefined, g.email)
  return [...found.values()]
}

/** The addresses alone, to paste anywhere: `a@x.com, b@y.org`. */
export function addressList(guests: Guest[]): string {
  return guests.map((g) => g.email).join(', ')
}

/**
 * Could a calendar send an invitation to this?
 *
 * As loose as the core's own test, on purpose -- one `@` with something
 * either side and no spaces -- because the server is the real judge, and a
 * stricter rule here would only turn away addresses that work.
 */
export function looksLikeEmail(text: string): boolean {
  return /^[^\s@]+@[^\s@]+$/.test(text.trim())
}
