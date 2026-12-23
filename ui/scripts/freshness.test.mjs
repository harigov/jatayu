// `lib/store/freshness.ts`: when an app's store may draw what it already has.

import { load, makeCheck, setClock } from './harness.mjs'

// Noon, so that an hour either way is still the same day.
setClock(new Date(2026, 11, 19, 12, 0, 0))
const { check, finish } = makeCheck()
const { module: lib, close } = await load('/src/lib/store/freshness.ts')
const { Freshness, FRESH_MS, readRecently } = lib

check('never read', readRecently(0), false)
check('just read', readRecently(Date.now()), true)
check('a minute ago', readRecently(Date.now() - FRESH_MS), false)

const fresh = new Freshness()
check('a new one is not current', fresh.current(), false)
fresh.landed()
check('current once landed', fresh.current(), true)
fresh.markStale()
check('not once a change is heard of', [fresh.current(), fresh.stale], [false, true])
fresh.landed()
check('a landing leaves stale to the store', fresh.current(), false)
fresh.stale = false
check('current again once the store clears it', fresh.current(), true)
fresh.landed(Date.now() - FRESH_MS - 1)
check('dated by when the read began', fresh.current(), false)
fresh.landed()
fresh.markStale()
fresh.reset()
check('reset forgets both', [fresh.current(), fresh.stale], [false, false])

await close()

// Read a second before midnight, asked a second after: another day.
setClock(new Date(2026, 11, 20, 0, 0, 1))
const again = await load('/src/lib/store/freshness.ts')
check('yesterday', again.module.readRecently(Date.now() - 2000), false)
await again.close()

finish('freshness')
