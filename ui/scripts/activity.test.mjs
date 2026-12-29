// Behaviour checks for the Activity page's rules -- see `lib/activity/activity.ts`.
//
// Every clock is passed in or made in local time, and every time a sentence
// names is worked out with `format.ts`'s own helpers, so this reads the same
// on a 12-hour clock and a 24-hour one, and in any time zone.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ window: globalThis, location: new URL('http://localhost/'), navigator: true })

const {
  modules: [lib, format],
  close,
} = await load(['/src/lib/activity/activity.ts', '/src/lib/format.ts'])
const {
  placeOfPart,
  byDay,
  fold,
  foldTitle,
  foldDetail,
  under,
  rowTime,
  partName,
  timeline,
  quietText,
  recordPlace,
  undoState,
  mergeFirst,
  searchedBack,
  workingLine,
} = lib
const { timeOfDay, friendlyDate } = format

/** Three in the afternoon on 3 December 2026, wherever this runs. */
const now = new Date(2026, 11, 3, 15, 0, 0)
const at = (day, hour, minute = 0) => new Date(2026, 11, day, hour, minute).toISOString()

let made = 0
const row = (over = {}) => ({
  id: `r${String(++made).padStart(3, '0')}`,
  at: at(3, 12),
  kind: 'notice',
  source: 'mail',
  text: 'Ana',
  outcome: 'done',
  ...over,
})
const shape = (entries) => entries.map((e) => (e.fold ? e.rows.length : 1))

// ── Addresses ────────────────────────────────────────────────────────────

assert.deepEqual(placeOfPart('recent'), { view: 'recent' })
assert.deepEqual(placeOfPart('needs'), { view: 'recent' })
assert.deepEqual(placeOfPart('did'), { view: 'work' })
assert.deepEqual(placeOfPart('mail'), { view: 'changes' })
assert.deepEqual(placeOfPart('notice:n1'), { view: 'notifications', notice: 'n1' })
assert.deepEqual(placeOfPart('row:a1'), { view: 'recent', row: 'a1' })
assert.equal(placeOfPart('notice:'), null)
assert.equal(placeOfPart('toString'), null)
assert.equal(placeOfPart(null), null)

// ── Days ─────────────────────────────────────────────────────────────────

const days = byDay([row({ at: at(3, 9) }), row({ at: at(3, 1) }), row({ at: at(2, 23, 59) })], now)
assert.deepEqual(
  days.map((d) => [d.label, d.rows.length]),
  [
    ['Today', 2],
    ['Yesterday', 1],
  ],
)

// ── Folding ──────────────────────────────────────────────────────────────

assert.deepEqual(shape(fold([row(), row()])), [1, 1], 'two are not folded')
assert.deepEqual(shape(fold([row(), row(), row(), row()])), [4])
for (const never of [{ outcome: 'failed' }, { asks: true }, { weighty: true }]) {
  assert.deepEqual(shape(fold([row(), row(), row(never), row()])), [1, 1, 1, 1])
}
const work = () => row({ kind: 'work', source: 'run' })
assert.deepEqual(shape(fold([work(), work(), work()])), [1, 1, 1], 'work is never folded')
const tool = (by) => row({ kind: 'tool', by, source: 'save_note' })
assert.deepEqual(shape(fold([tool('A'), tool('A'), tool('B'), tool('B'), tool('B')])), [1, 1, 3])
const chat = (conversation) => row({ kind: 'chat', source: undefined, conversation })
assert.deepEqual(shape(fold([chat('c'), chat('c'), chat('c'), chat('d')])), [3, 1])

const people = ['Dr. Rao', 'Ana Costa', 'Sam', 'Petra'].map((text) => row({ text }))
assert.equal(foldTitle(people), 'Dr. Rao, Ana Costa and 2 more')
assert.equal(foldTitle([row(), row(), row()]), 'Ana')
assert.equal(foldDetail(people, 'Mail'), '4 notifications from Mail')
assert.equal(foldDetail([tool('Claude Code')], 'x'), '1 thing done by Claude Code')

// ── What a row says ──────────────────────────────────────────────────────

assert.equal(
  under(row({ outcome: 'failed', detail: 'Sign in again' }), 'Health'),
  'Failed · Sign in again',
)
assert.equal(
  under(
    row({
      kind: 'work',
      text: 'Nightly review: 3 changes',
      parts: [{ text: 'Moved it' }, { text: 'b' }, { text: 'c' }],
    }),
    '',
  ),
  'Moved it, and 2 more',
)
assert.equal(
  under(row({ kind: 'tool', by: 'Claude Code', why: 'You asked' }), ''),
  'Claude Code · You asked',
)
assert.equal(under(row({ detail: '' }), 'Mail'), 'Mail')

const used = row({ kind: 'use', at: at(3, 14, 10), until: at(3, 14, 25) })
assert.equal(rowTime(used), `${timeOfDay(new Date(used.at))} – ${timeOfDay(new Date(used.until))}`)

// ── Part names and the timeline ──────────────────────────────────────────

const apps = { notes: 'Notes', mail: 'Mail' }
assert.equal(partName({ text: 'Deleted a note' }, apps), 'Deleted a note')
assert.equal(partName({ app: 'mail' }, apps), 'Mail')
assert.equal(partName({ app: 'gone' }, apps), 'Jatayu')

const screen = (from, to, app) => ({ at: at(3, 13, from), until: at(3, 13, to), app })
const line = timeline([
  { at: at(3, 13, 22), text: 'Deleted a note' },
  screen(0, 8, 'notes'),
  screen(10, 14, 'mail'),
  screen(14, 25, 'money'),
])
assert.deepEqual(
  line.map((i) => i.type),
  ['screens', 'quiet', 'screens', 'done'],
)
assert.equal(line[1].minutes, 2, 'a quiet of two minutes is drawn')
assert.equal(line[2].spans.length, 2, 'apps one after another share a line')
assert.deepEqual(
  timeline([screen(0, 8, 'notes'), screen(9, 14, 'mail')]).map((i) => i.type),
  ['screens'],
  'a shorter one is not',
)
assert.deepEqual(
  timeline([
    screen(0, 1, 'notes'),
    { at: at(3, 13, 0), until: at(3, 13, 8), text: 'Edited a note' },
    screen(8, 9, 'notes'),
  ]).map((i) => i.type),
  ['screens', 'done', 'quiet', 'screens'],
  'a note edited before and after a quiet does not hide it',
)
assert.equal(quietText(2), 'Quiet for 2 minutes')

// ── Opening and undoing ──────────────────────────────────────────────────

assert.deepEqual(recordPlace({ kind: 'task', id: 't' }), { section: 'todo', item: 't' })
assert.deepEqual(recordPlace({ kind: 'note', id: 'n' }), { section: 'notes', item: 'note:n' })
assert.equal(recordPlace({ kind: 'memory', id: 'm' }), null)
assert.equal(recordPlace(undefined), null)

const part = { at: at(3, 9), change: 'c1' }
assert.equal(undoState(part, [{ id: 'c1' }], now), 'undo')
assert.equal(undoState(part, [{ id: 'c1', undoneAt: at(3, 10) }], now), 'undone')
assert.equal(undoState(part, [], now), null)
assert.equal(undoState({ ...part, at: new Date(2026, 9, 1).toISOString() }, [], now), 'gone')
assert.equal(undoState({ at: at(3, 9) }, [], now), null)

// ── Pages ────────────────────────────────────────────────────────────────

const a = row({ at: at(3, 12) })
const b = row({ at: at(3, 11) })
const c = row({ at: at(3, 10) })
const n = row({ at: at(3, 13) })
const cursor = (r) => ({ at: r.at, id: r.id })
const merged = mergeFirst([a, b, c], cursor(c), { rows: [n, a], next: cursor(a) }, 2)
assert.deepEqual(
  merged.rows.map((r) => r.id),
  [n.id, a.id, b.id, c.id],
  'a refresh takes nothing off the screen',
)
assert.deepEqual(merged.next, cursor(c))
assert.deepEqual(mergeFirst([a, b], cursor(b), { rows: [n], next: null }, 2), {
  rows: [n],
  next: null,
})
assert.deepEqual(
  mergeFirst([], cursor(c), { rows: [], next: cursor(a) }, 2).next,
  cursor(c),
  'a search that has found nothing goes on from where it had got to',
)
assert.equal(
  mergeFirst([], null, { rows: [], next: cursor(a) }, 2).next,
  null,
  'or is over when all of it was looked through',
)
assert.deepEqual(
  mergeFirst([b, c], cursor(c), { rows: [n, a], next: cursor(a) }, 2),
  { rows: [n, a], next: cursor(a) },
  'what came between the new page and the old rows is still to be read',
)

assert.equal(
  searchedBack(at(1, 9), new Date(2027, 1, 1)),
  `Searched back to ${friendlyDate('2026-12-01', new Date(2027, 1, 1))}`,
)
assert.equal(searchedBack(at(3, 9), now), 'Searched back to today')

assert.equal(
  workingLine({
    kind: { type: 'research', question: 'heat pumps', brief: '' },
    progress: 'reading energy.gov',
  }),
  'Research: heat pumps · reading energy.gov',
)

await close()
