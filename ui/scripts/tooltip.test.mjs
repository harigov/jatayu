// What a tooltip says and where it goes (`lib/ui/tooltip.ts`).
//
// The rules are the table in docs/plans/consistency.md. Each goes wrong
// quietly: a tooltip that repeats the button under it, or one half off the
// window, looks like a small untidiness and is on every screen.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/ui/tooltip.ts')
const { hasWords, placeTip, tipFor, TIP_EDGE, TIP_GAP } = module

const on = (more) => tipFor({ title: '', name: '', words: '', control: true, cut: false, ...more })

// An icon says its name, and its key.
assert.deepEqual(on({ name: 'Archive' }), { text: 'Archive', keys: undefined })
assert.deepEqual(on({ name: 'Archive', keys: 'e' }), { text: 'Archive', keys: 'e' })
// A count on it is not words.
assert.equal(on({ name: 'Notifications', words: '3' })?.text, 'Notifications')

// Words on it are not said again, unless there is a key to add.
assert.equal(on({ words: 'Reply' }), null)
assert.equal(on({ name: 'Reply to Dana', words: 'Reply' }), null)
assert.equal(on({ title: 'Reply', words: 'Reply' }), null)
assert.deepEqual(on({ words: 'Reply', keys: 'r' }), { text: 'Reply', keys: 'r' })

// Words cut short are said whole.
const long = 'Notes from the harbour, the second week of the crossing'
assert.equal(on({ title: long, words: long, control: false, cut: true })?.text, long)
assert.equal(on({ title: long, words: long, control: false }), null)

// Anything else a title says is said, on a control or not.
assert.equal(
  on({ title: 'Saturday 14 November, 10:32', words: 'Sat', control: false })?.text,
  'Saturday 14 November, 10:32',
)
assert.equal(on({ title: '  Two\n   lines ' })?.text, 'Two lines')

// Something that only has a name for a screen reader stays quiet.
assert.equal(on({ name: 'Messages', control: false }), null)
assert.equal(on({ keys: 'e', control: false }), null)

assert.equal(hasWords('3'), false)
assert.equal(hasWords('HG'), false)
assert.equal(hasWords('Été'), true, 'letters of any alphabet')

// ── Where it goes ─────────────────────────────────────────────────────

const view = { width: 1000, height: 600 }
const tip = { width: 100, height: 24 }
const at = (left, top, width = 32, height = 32) => ({ left, top, width, height })

// Under it, and centred on it.
assert.deepEqual(placeTip(at(484, 100), tip, view), { left: 450, top: 132 + TIP_GAP })
// Above, when there is no room below.
assert.deepEqual(placeTip(at(484, 560), tip, view), { left: 450, top: 560 - TIP_GAP - 24 })
// Never past an edge.
assert.equal(placeTip(at(0, 100), tip, view).left, TIP_EDGE)
assert.equal(placeTip(at(968, 100), tip, view).left, 1000 - 100 - TIP_EDGE)
// By the pointer on a wide row, and by the middle on a small button.
assert.equal(placeTip(at(0, 100, 900), tip, view, 300).left, 250)
assert.equal(placeTip(at(484, 100), tip, view, 486).left, 450)
// Wider than the window: the start of the words shows, not the middle.
assert.equal(placeTip(at(484, 100), { width: 1200, height: 24 }, view).left, TIP_EDGE)

console.log('tooltip: ok')
await close()
