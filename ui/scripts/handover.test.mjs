// How a window of one app names what another app is to open -- see
// `lib/shell/handover.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: rules, close } = await load('/src/lib/shell/handover.ts')
const { handover, handedRecord } = rules

// The kinds the shell already knows keep their names.
assert.deepEqual(handover('todo', 't1'), { kind: 'task', id: 't1' })
assert.deepEqual(handover('mail', 'thread:a'), { kind: 'thread', id: 'a' })
assert.deepEqual(handover('notes', 'note:n'), { kind: 'note', id: 'n' })
assert.deepEqual(handover('calendar', 'event:e'), { kind: 'event', id: 'e' })
assert.deepEqual(handover('journal', 'entry:j'), { kind: 'entry', id: 'j' })
// Everything else goes by its app.
assert.deepEqual(handover('mail', 'draft:d'), { kind: 'mail', id: 'draft:d' })
assert.deepEqual(handover('todo', 'scope:goals'), { kind: 'todo', id: 'scope:goals' })
assert.deepEqual(handover('practice', 'p1'), { kind: 'practice', id: 'p1' })

// And each comes back as it went.
for (const [section, item] of [
  ['todo', 't1'],
  ['todo', 'project:p'],
  ['mail', 'thread:a'],
  ['mail', 'search:from:a@b.example'],
  ['calendar', 'uid:cal:u:1'],
  ['calendar', 'event:e'],
  ['notes', 'note:n'],
  ['journal', 'entry:j'],
  ['health', 'medications'],
  ['library', 'item:i'],
  ['files', 'read:{"id":"f","page":3}'],
]) {
  assert.deepEqual(handedRecord(handover(section, item)), { section, item })
}

assert.deepEqual(handedRecord({ kind: 'files', id: '' }), { section: 'files', item: null })
assert.equal(handedRecord({ kind: 'constructor', id: 'x' }), null)
assert.equal(handedRecord(null), null)

await close()
console.log('handover: all checks passed')
