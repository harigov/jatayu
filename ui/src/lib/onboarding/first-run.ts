// The rules behind the first run's screens: which apps it offers together,
// the town a time zone suggests, and how the little it learns about somebody
// is written into "About you". Pure, and checked by
// `scripts/first-run.test.mjs`.

import type { Section } from '../apps'
import type { InterviewAnswers } from '../types'
import { composeAbout } from './interview'

/**
 * The apps the first run offers, in the order it shows them, and whether each
 * starts on. Home, the journal and the assistant are not offered: they are
 * always there. What is not picked is switched off, which hides it and deletes
 * nothing.
 */
export const OFFERED: { section: Section; on: boolean }[] = [
  { section: 'mail', on: true },
  { section: 'calendar', on: true },
  { section: 'todo', on: true },
  { section: 'notes', on: true },
  { section: 'feed', on: false },
  { section: 'library', on: false },
  { section: 'health', on: false },
  { section: 'money', on: false },
  { section: 'files', on: false },
  { section: 'practice', on: false },
  { section: 'screentime', on: false },
]

/** The town in a time zone's name: "America/Los_Angeles" is Los Angeles. A
 *  guess, shown in the field to be changed; nothing for a zone that names no
 *  place ("UTC", "Etc/GMT+3"). */
export function townOf(zone: string | undefined): string {
  const [region, ...rest] = (zone ?? '').split('/')
  const town = rest.at(-1)
  if (!town || region === 'Etc' || region === 'SystemV') return ''
  return town.replace(/_/g, ' ')
}

/** A full name as the computer's account has it, parted into first and last.
 *  One word is a first name. */
export function splitName(full: string | undefined): { first: string; last: string } {
  const [first = '', ...rest] = (full ?? '').split(/\s+/).filter(Boolean)
  return { first, last: rest.join(' ') }
}

/**
 * "About you" once `now` is known, given what it said when only `before` was.
 *
 * What the first run writes there it may write again a screen later with one
 * more answer in it, so its own earlier words are replaced; anything the
 * person wrote is kept, with ours after it.
 */
export function aboutWith(about: string, before: InterviewAnswers, now: InterviewAnswers): string {
  const old = composeAbout(before)
  const next = composeAbout(now)
  if (!next || about.includes(next)) return about
  if (old && about.includes(old)) return about.replace(old, next)
  return about.trim() ? `${about.trim()}\n\n${next}` : next
}

/** At most this many things that matter are asked for: more is a list, and a
 *  list is not what matters. */
export const MATTERS = 3

/** A download's size as somebody would say it: "480 MB", "1.2 GB". */
export function aboutBytes(bytes: number): string {
  const mb = bytes / 1_000_000
  if (mb >= 950) return `${(mb / 1000).toFixed(1).replace(/\.0$/, '')} GB`
  return `${Math.max(10, Math.round(mb / 10) * 10)} MB`
}

/** Where a new vault is kept, and whether it goes without a password. */
export interface Storage {
  backend: string
  /** What the chosen backend asked for; empty for a folder here. */
  settings: Record<string, string>
  /** No password, and so nothing encrypted. */
  open: boolean
}
