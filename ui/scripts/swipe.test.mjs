// Behaviour checks for how far a row is swiped, and how far a list is pulled:
// the rules in `src/lib/ui/swipe.ts` and `src/lib/ui/pull-refresh.ts`, which
// `SwipeRow.svelte` and the pulled list only draw.

import { load, makeCheck, stubBrowser } from './harness.mjs'

// `pull-refresh.ts` reads the phone's state, which was written for a browser.
stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
})

const {
  modules: [swipe, pull],
  close,
} = await load(['/src/lib/ui/swipe.ts', '/src/lib/ui/pull-refresh.ts'], { svelte: true })
const { SWIPE_ARMED, armed, give, released } = swipe
const { PULL_AT, pulledBy } = pull
const { check, ok, finish } = makeCheck()

const WIDTH = 400
const FAR = 0.55 * WIDTH

// armed: nothing short of the first step, the first up to the far one, the
// second beyond it, and only ever the first where there is only one.
check('armed: at rest', armed(0, WIDTH, 2), null)
check('armed: short of the first step', armed(SWIPE_ARMED - 1, WIDTH, 2), null)
check('armed: the first step', armed(SWIPE_ARMED, WIDTH, 2), 0)
check('armed: between', armed(FAR - 1, WIDTH, 2), 0)
check('armed: the far step', armed(FAR, WIDTH, 2), 1)
check('armed: to the left is the same', armed(-FAR, WIDTH, 2), 1)
check('armed: one action never reaches a second', armed(FAR + 50, WIDTH, 1), 0)
check('armed: nothing to do', armed(200, WIDTH, 0), null)
// On a narrow row the far step is never nearer than twice the first.
check('armed: narrow row', armed(SWIPE_ARMED * 2 - 1, 100, 2), 0)
check('armed: narrow row, far', armed(SWIPE_ARMED * 2, 100, 2), 1)

// released: where it is, unless a flick says otherwise.
check('released: let go short', released(30, WIDTH, 2, 0), null)
check('released: let go past the first', released(100, WIDTH, 2, 0.1), 0)
check('released: let go past the far one', released(FAR + 10, WIDTH, 2, 0.1), 1)
check('released: a flick from part-way', released(40, WIDTH, 2, 0.9), 0)
check('released: a flick to the left', released(-40, WIDTH, 2, -0.9), 0)
check('released: a flick that has barely moved', released(10, WIDTH, 2, 0.9), null)
check('released: a slow drag short of the step', released(60, WIDTH, 2, 0.2), null)
check('released: thrown back from armed', released(100, WIDTH, 2, -0.9), null)
check('released: a flick the wrong way', released(40, WIDTH, 2, -0.9), null)
check('released: nothing to do', released(100, WIDTH, 0, 0.9), null)

// give: with the finger where there is something to do, barely where not.
check('give: a side with actions', give(80, 2, 0), 80)
check('give: the other side', give(-80, 2, 1), -80)
check('give: a side with none', give(80, 0, 2), 80 * 0.12)
check('give: a side with none, left', give(-80, 2, 0), -80 * 0.12)

// pulledBy: nothing for a push up, less than the finger, never past the end.
check('pulledBy: up', pulledBy(-20), 0)
check('pulledBy: still', pulledBy(0), 0)
ok('pulledBy: slower than the finger', pulledBy(100) < 100 / 2)
ok('pulledBy: more is more', pulledBy(200) > pulledBy(100))
ok('pulledBy: never past its end', pulledBy(5000) < 104)
ok('pulledBy: the threshold can be reached', pulledBy(400) >= PULL_AT)
ok('pulledBy: and is not there at once', pulledBy(40) < PULL_AT)

close()
finish('swipe')
