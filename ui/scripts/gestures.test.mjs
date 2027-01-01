// Behaviour checks for what letting go of a drag does, everywhere something
// moves with a finger: the rules in `src/lib/ui`'s `finger.ts`,
// `swipe-between.ts`, `drag-close.ts`, `swipe-away.ts`, `zoom.ts`,
// `hold-drag.ts` and `reorder.ts`, and the sidebar's drawer. And for what
// `:hover` becomes on a screen that is touched (`touch-hover.mjs`).

import { globSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { load, makeCheck, stubBrowser } from './harness.mjs'
import { touchable } from './touch-hover.mjs'

stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
})

const {
  modules: [finger, between, close_, away, zoom, hold, order, drawer],
  close,
} = await load(
  [
    '/src/lib/ui/finger.ts',
    '/src/lib/ui/swipe-between.ts',
    '/src/lib/ui/drag-close.ts',
    '/src/lib/ui/swipe-away.ts',
    '/src/lib/ui/zoom.ts',
    '/src/lib/ui/hold-drag.ts',
    '/src/lib/ui/reorder.ts',
    '/src/lib/shell/drawer.ts',
  ],
  { svelte: true },
)
const { check, ok, finish } = makeCheck()

// ── One touch, one owner ─────────────────────────────────────────────────
const row = {}
const page = {}
check('touch: the first to ask has it', finger.takeTouch(row), true)
check('touch: and still has it', finger.takeTouch(row), true)
check('touch: the next does not', finger.takeTouch(page), false)
check('touch: and is told so', finger.touchTaken(page), true)
check('touch: its own is not taken from it', finger.touchTaken(row), false)
finger.leaveTouch(page)
check('touch: only its owner lets it go', finger.takeTouch(page), false)
finger.leaveTouch(row)
check('touch: let go, it is anybody’s', finger.takeTouch(page), true)
finger.leaveTouch(page)

// ── How far, how fast ────────────────────────────────────────────────────
check('rubber: at rest', finger.rubber(0), 0)
ok('rubber: gives a little', finger.rubber(40) > 0 && finger.rubber(40) < 40)
ok('rubber: never past its limit', finger.rubber(5000, 64) <= 64)
check('rubber: the same both ways', finger.rubber(-40), -finger.rubber(40))

const trail = [
  { x: 0, y: 0, at: 0 },
  { x: 40, y: 10, at: 20 },
]
check('speed: pixels a millisecond', finger.speedOf(trail, 25), { x: 2, y: 0.5 })
check('speed: none once it has stopped', finger.speedOf(trail, 400), { x: 0, y: 0 })
check('speed: none from one place', finger.speedOf([trail[0]], 5), { x: 0, y: 0 })

// ── Sideways to the next ─────────────────────────────────────────────────
const both = { next: true, prev: true }
const { turned } = between
check('turn: not far enough', turned(-60, 400, 0, both), 0)
check('turn: far enough to the left is the next', turned(-130, 400, 0, both), 1)
check('turn: far enough to the right is the one before', turned(130, 400, 0, both), -1)
check('turn: a flick', turned(-30, 400, -0.6, both), 1)
check('turn: a flick too short to have been meant', turned(-12, 400, -0.9, both), 0)
check('turn: thrown back', turned(-200, 400, 0.5, both), 0)
check('turn: nothing that way', turned(-300, 400, -1, { next: false, prev: true }), 0)

// ── Down to close ────────────────────────────────────────────────────────
const { dropped } = close_
check('drop: a little', dropped(40, 600, 0), false)
check('drop: a quarter of it', dropped(150, 600, 0), true)
check('drop: as far as anything need go', dropped(185, 2000, 0), true)
check('drop: thrown', dropped(30, 600, 0.9), true)
check('drop: back up again', dropped(200, 600, -0.4), false)
check('drop: upwards', dropped(-200, 600, -2), false)

// ── Off the screen ───────────────────────────────────────────────────────
const { sentAway } = away
check('away: either way', [sentAway(150, 360, 0), sentAway(-150, 360, 0)], [true, true])
check('away: a flick', sentAway(-30, 360, -0.7), true)
check('away: thrown back', sentAway(-150, 360, 0.7), false)
check('away: barely touched', sentAway(8, 360, 2), false)

// ── The drawer ───────────────────────────────────────────────────────────
const { carried } = drawer
check('drawer: a third of the way', carried(120, 320, 0), true)
check('drawer: not as far', carried(80, 320, 0), false)
check('drawer: a flick', carried(40, 320, 0.8), true)
check('drawer: the other way', carried(-120, 320, -1), false)

// ── Looking closer ───────────────────────────────────────────────────────
const { WHOLE, kept, zoomAt } = zoom
const closer = zoomAt(WHOLE, 2, 50, -20)
check('zoom: what is under the finger stays there', closer, { scale: 2, x: -50, y: 20 })
check('zoom: and back again', zoomAt(closer, 1, 50, -20), { scale: 1, x: 0, y: 0 })
const box = { width: 400, height: 800 }
const wide = { width: 400, height: 300 }
check('kept: the whole of it is in the middle', kept({ scale: 1, x: 90, y: 90 }, wide, box), WHOLE)
check('kept: no further than its edge', kept({ scale: 2, x: 900, y: 0 }, wide, box), {
  scale: 2,
  x: 200,
  y: 0,
})
check('kept: still shorter than the screen', kept({ scale: 2, x: 0, y: 50 }, wide, box).y, 0)
check('kept: taller than it', kept({ scale: 4, x: 0, y: -900 }, wide, box).y, -200)

// ── In the hand ──────────────────────────────────────────────────────────
const { nudge } = hold
check('nudge: in the middle', nudge(400, 100, 700), 0)
ok('nudge: near the top, up', nudge(110, 100, 700) < 0)
ok('nudge: near the foot, down', nudge(690, 100, 700) > 0)
ok('nudge: faster the nearer', nudge(695, 100, 700) > nudge(650, 100, 700))
check('nudge: too short a list to be scrolled from its ends', nudge(110, 100, 200), 0)

// Four rows, the third taller than the rest.
const places = [
  { id: 'a', at: 0, size: 40 },
  { id: 'b', at: 40, size: 40 },
  { id: 'c', at: 80, size: 80 },
  { id: 'd', at: 160, size: 40 },
]
const { placeFor, shifts } = order
check('order: where it was', placeFor(places, 1, 40), 1)
check('order: not yet past the next', placeFor(places, 1, 70), 1)
check('order: past it', placeFor(places, 1, 90), 2)
check('order: to the end', placeFor(places, 1, 400), 3)
check('order: to the start', placeFor(places, 3, -50), 0)
check('order: the others close up and make room', shifts(places, 0, 2), [0, -40, -40, 0])
check('order: taken up the list', shifts(places, 3, 1), [0, 40, 40, 0])
check('order: back where it was, nothing moves', shifts(places, 1, 1), [0, 0, 0, 0])

// ── `:hover`, touched ────────────────────────────────────────────────────
ok(
  'hover: a pointer’s, and a finger’s press',
  /:is\(:hover:where\(.*\), :active:where\(/.test(touchable('.row:hover')),
)
ok('hover: what it is about stays', touchable('.row:hover .name').endsWith(' .name'))
check('hover: both of two', touchable('.a:hover, .b:hover').match(/:active/g)?.length, 2)
check(
  'hover: not after a pseudo-element, which may not hold it',
  touchable('::-webkit-scrollbar-thumb:hover'),
  '::-webkit-scrollbar-thumb:hover',
)
// On a tablet a tap on the row is the way to the buttons it brings out.
const TABLET = ':not([data-touch][data-phone])'
for (const s of [
  '.row:hover .delete',
  '.row:hover > .x',
  '.a:not(:hover) .b',
  '.a:is(:hover, .on) .b',
])
  ok(`hover: ${s} is left to a tablet`, touchable(s).includes(TABLET))
for (const s of [
  '.row:hover',
  '.list .row:hover',
  '.a:hover:not(.b .c)',
  '.a:hover, .b .c',
  '.b:hover::after',
])
  ok(`hover: ${s} is while pressed`, !touchable(s).includes(TABLET))
check('hover: nothing to do', touchable('.row:focus-visible'), '.row:focus-visible')

// ── A mouse's drag is not a finger's ─────────────────────────────────────
// HTML's own drag and drop takes the long press on a phone and then loses the
// finger, so what is dragged by a mouse says `!phone.on`, and is picked up by
// `hold-drag.ts` or `reorder.ts` there.
const NOT_DRAWN_ON_A_PHONE = ['calendar/MonthGrid.svelte', 'health/HealthSources.svelte']
const components = fileURLToPath(new URL('../src/components/', import.meta.url))
const dragged = globSync('**/*.svelte', { cwd: components }).filter((file) => {
  const markup = readFileSync(components + file, 'utf8').split('<style')[0]
  return [...markup.matchAll(/\sdraggable=(\{[^}]*\}|"[^"]*")/g)].some(
    ([, value]) => value !== '"false"' && value !== '{false}' && !value.includes('!phone.on'),
  )
})
check('a drag by mouse is off on a phone', dragged.sort(), NOT_DRAWN_ON_A_PHONE)

close()
finish('gestures')
