// What a key finds to press (`lib/ui/offers.ts`).
//
// Delete, done and undo are buttons in a bar, and a key presses the button. So
// what is checked here is which button: the one drawn last, never one that is
// disabled, and nothing at all once its bar has gone -- a key that pressed the
// Delete of a page closed a moment ago would delete something nobody can see.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/ui/offers.ts')
const { offer, offered, offeredNew } = module

const action = (id, more = {}) => ({ id, label: id, icon: 'tick', onclick() {}, ...more })

assert.equal(offered('delete'), null, 'no bar, nothing to press')

const list = action('delete', { label: 'Delete what is ticked' })
const leaveList = offer(() => [action('archive'), list])
assert.equal(offered('delete'), list)
assert.equal(offered('move'), null, 'a bar without it')

// A page is drawn over its list, and is what somebody is looking at.
const page = action('delete', { label: 'Delete this' })
const leavePage = offer(() => [page])
assert.equal(offered('delete'), page, 'the bar drawn last wins')
assert.equal(offered('archive')?.id, 'archive', 'the one under it still answers for the rest')

leavePage()
assert.equal(offered('delete'), list, 'a closed page is out of the way')
leavePage()
assert.equal(offered('delete'), list, 'leaving twice takes nobody else with it')

// Read when the key is pressed, not when the bar was drawn.
let busy = false
const leaveLive = offer(() => [busy ? null : action('done'), false, undefined])
assert.equal(offered('done')?.id, 'done')
busy = true
assert.equal(offered('done'), null)
leaveLive()

// Disabled is an answer: the key does not go looking for another one behind.
const leaveDisabled = offer(() => [action('delete', { disabled: true })])
assert.equal(offered('delete'), null, 'a disabled button is not pressed, nor the one under it')
leaveDisabled()

leaveList()
assert.equal(offered('delete'), null)

// ── What C starts ─────────────────────────────────────────────────────────
assert.equal(offeredNew(), null, 'nothing on screen has a +')
const rule = action('new-rule', { icon: 'plus', primary: true })
const leaveRules = offer(() => [action('add-card', { icon: 'plus' }), rule])
assert.equal(offeredNew(), rule, 'the main one, and not another +')
const leaveOff = offer(() => [{ ...rule, id: 'off', disabled: true }])
assert.equal(offeredNew()?.id, 'off', 'one that is off is not passed over')
leaveOff()
const leaveRead = offer(() => [action('mark-read', { icon: 'tick', primary: true })])
assert.equal(offeredNew(), rule, 'marking all read starts nothing')
leaveRead()
leaveRules()

console.log('offers: ok')
await close()
