// Which taps put an iPhone's keyboard away -- `src/lib/ui/keyboard-away.ts`.

import { load, makeCheck, stubBrowser } from './harness.mjs'

let listened = 0
stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/'),
})
globalThis.addEventListener = () => (listened += 1)

const { module: m, close } = await load('/src/lib/ui/keyboard-away.ts', { svelte: true })
const { check, finish } = makeCheck()

/** An element whose nearest match for the selector is `found`. */
const inside = (found) => ({ closest: () => found })

check('a tap on nothing in particular', m.tapPutsAway(inside(null)), true)
check('a tap in a field, or on a button', m.tapPutsAway(inside({})), false)
check('a tap on the document', m.tapPutsAway({}), false)
check('a tap on nothing at all', m.tapPutsAway(null), false)

// Beside a browser, or in the Android app, nothing listens at all.
listened = 0
m.putKeyboardAwayOnTap()
check('only the iPhone app listens', listened, 0)

await close()
finish('keyboard-away')
