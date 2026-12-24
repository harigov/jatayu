// Behaviour checks for the Feed home's pure figures -- see `lib/feed/feedhome.ts`.
//
// What goes quietly wrong here is a day: a record at 23:30 counted on the
// next day, a week that is eight days long, a show counted twice because its
// name differs in case. Dates are built in local time, as the code reads them.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: lib, close } = await load('/src/lib/feed/feedhome.ts')
const {
  activityDays,
  activitySentence,
  ageWords,
  backlogNote,
  backlogSources,
  countBetween,
  dayKey,
  topSources,
  weekNote,
} = lib

const now = new Date(2026, 11, 19, 12, 0, 0)
const at = (month, day, h = 9) => new Date(2026, month, day, h, 0, 0).toISOString()
const rec = (source, mode, lastAt) => ({ source, mode, lastAt })

// ── days ──────────────────────────────────────────────────────────────

assert.equal(dayKey(new Date(2026, 0, 5, 23, 59)), '2026-01-05')

const days = activityDays([], now)
assert.equal(days.length, 14)
assert.equal(days[0].date, '2026-12-06')
assert.equal(days.at(-1).date, '2026-12-19', 'ends today')

const filled = activityDays(
  [
    rec('A', 'read', at(11, 19)),
    rec('A', 'read', new Date(2026, 11, 18, 23, 30).toISOString()),
    rec('B', 'listen', at(11, 18)),
    rec('B', 'watch', at(11, 18)),
    rec('C', 'read', at(11, 5)),
    rec('C', 'read', 'not a date'),
  ],
  now,
)
assert.deepEqual(filled.at(-1), { date: '2026-12-19', read: 1, heard: 0 })
assert.deepEqual(filled.at(-2), { date: '2026-12-18', read: 1, heard: 2 }, '23:30 stays on its day')
assert.equal(
  filled.reduce((n, d) => n + d.read + d.heard, 0),
  4,
  'a day outside the window and a bad date are not counted',
)

// ── weeks ─────────────────────────────────────────────────────────────

const week = [
  rec('A', 'read', at(11, 19)),
  rec('A', 'read', at(11, 13)),
  rec('A', 'read', at(11, 12)),
  rec('A', 'read', at(11, 6)),
]
assert.equal(countBetween(week, now, 7), 2, 'today and the six days before it')
assert.equal(countBetween(week, now, 7, 7), 2, 'the seven before that')
assert.equal(weekNote(0, 0), '')
assert.equal(weekNote(3, 0), 'Nothing the week before')
assert.equal(weekNote(3, 3), 'The same as last week')
assert.equal(weekNote(5, 3), '2 more than last week')
assert.equal(weekNote(1, 4), '3 fewer than last week')

// ── top sources ───────────────────────────────────────────────────────

const sources = [
  { id: 's1', title: 'Daring Fireball', unread: 3 },
  { id: 's2', title: 'The Daily', unread: 0 },
]
const top = topSources(
  [
    rec('daring fireball ', 'read', at(11, 18)),
    rec('Daring Fireball', 'read', at(11, 17)),
    rec('The Daily', 'listen', at(11, 17)),
    rec('The Daily', 'listen', at(11, 16)),
    rec('The Daily', 'listen', at(11, 15)),
    rec('Old show', 'listen', at(10, 1)),
    rec('My shelf', 'read', at(11, 2)),
    rec('', 'read', at(11, 2)),
  ],
  sources,
  now,
)
assert.deepEqual(
  top.map((t) => [t.title, t.id, t.read, t.heard]),
  [
    ['The Daily', 's2', 0, 3],
    ['Daring Fireball', 's1', 2, 0],
    ['My shelf', null, 1, 0],
  ],
  'names match whatever the case; a month ago and a blank source are left out',
)
assert.equal(topSources([rec('A', 'read', at(11, 18))], [], now, 30, 0).length, 0)

// ── backlog ───────────────────────────────────────────────────────────

assert.deepEqual(
  backlogSources(
    [
      { id: 'a', title: 'B', unread: 4 },
      { id: 'b', title: 'A', unread: 4 },
      { id: 'c', title: 'C', unread: 0 },
      { id: 'd', title: 'D', unread: 9 },
    ],
    2,
  ).map((s) => s.id),
  ['d', 'b'],
  'most unread first, ties by name, none with nothing unread',
)

assert.equal(ageWords(at(11, 19, 8), now), 'today')
assert.equal(ageWords(at(11, 18, 8), now), '1 day')
assert.equal(ageWords(at(11, 14), now), '5 days')
assert.equal(ageWords(at(10, 19), now), '4 weeks')
assert.equal(ageWords(at(8, 19), now), '3 months')
assert.equal(ageWords('nope', now), '')
const row = { id: 'a', title: 'A', unread: 5, oldestAt: at(11, 9), more: false }
assert.equal(backlogNote(row, now), 'Oldest is 10 days old')
assert.equal(backlogNote({ ...row, more: true }, now), 'Oldest is at least 10 days old')
assert.equal(backlogNote({ ...row, oldestAt: null }, now), '')

// ── the sentence ──────────────────────────────────────────────────────

assert.equal(activitySentence(days), 'Nothing read or played in this time.')
assert.equal(activitySentence(filled), '2 stories read and 2 episodes heard in 14 days.')
assert.equal(
  activitySentence([
    { date: 'x', read: 1, heard: 0 },
    { date: 'y', read: 0, heard: 1 },
  ]),
  '1 story read and 1 episode heard in 2 days.',
  'the length is the length given',
)

await close()
console.log('feedhome: all checks passed')
