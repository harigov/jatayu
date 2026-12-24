// How a card is drawn: which ones are painted and as what sky
// (`lib/boards/scenes.ts`), the line through a chart's points
// (`lib/ui/curve.ts`), and a stored colour on a dark card
// (`lib/ui/shown-color.ts`).

import { load, makeCheck } from './harness.mjs'

const {
  modules: [scenes, curves, colors, dashboard],
  close,
} = await load([
  '/src/lib/boards/scenes.ts',
  '/src/lib/ui/curve.ts',
  '/src/lib/ui/shown-color.ts',
  '/src/lib/boards/dashboard.ts',
])
const { check, ok, finish } = makeCheck()

// ── which cards are painted ──────────────────────────────────────────

const painted = dashboard.WIDGET_TYPES.filter((type) => scenes.sceneOf(type))
check('the painted cards', painted.length, 12)
check('a card of rows is paper', scenes.sceneOf('todayTasks'), null)
check('the 3D body stands on the console', scenes.sceneOf('healthBody'), 'console')

check('the sky by the hour', [0, 4, 5, 10, 11, 16, 17, 20, 21, 23].map(scenes.skyAt), [
  'night',
  'night',
  'dawn',
  'dawn',
  'day',
  'day',
  'dusk',
  'dusk',
  'night',
  'night',
])

for (const [words, hour, sky] of [
  ['clear', 12, 'day'],
  ['clear', 2, 'night'],
  ['mainly clear', 9, 'day'],
  ['partly cloudy', 12, 'day'],
  ['partly cloudy', 22, 'night'],
  ['overcast', 12, 'cloud'],
  ['cloudy', 23, 'cloud'],
  ['depositing rime fog', 7, 'cloud'],
  ['Light rain', 12, 'rain'],
  ['light drizzle', 12, 'rain'],
  ['slight rain showers', 2, 'rain'],
  ['snow showers', 12, 'snow'],
  ['thunderstorm with slight hail', 12, 'storm'],
  [null, 12, 'day'],
  [undefined, 23, 'night'],
]) {
  check(`${words} at ${hour}`, scenes.skyIn(words, hour), sky)
}

// ── the line through a chart's points ────────────────────────────────

const { curve, underCurve } = curves
check('no points, no line', [curve([]), underCurve([], 10)], ['', ''])
check('one point is a place', curve([{ x: 1, y: 2 }]), 'M1,2')
check('one point has nothing under it', underCurve([{ x: 1, y: 2 }], 10), '')
check('two points are a straight line', curve([{ x: 0, y: 0 }, { x: 10, y: 5 }]), 'M0,0L10,5') // prettier-ignore
check('the wash is closed down to the floor', underCurve([{ x: 0, y: 0 }, { x: 10, y: 5 }], 20), 'M0,0L10,5L10,20L0,20Z') // prettier-ignore

/** Every number pair of a path, in order: ends and handles alike. */
const pairs = (path) => [...path.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => [+m[1], +m[2]])

/** The heights the curve really takes, sampled along each piece. */
function heights(path) {
  const all = pairs(path)
  const out = []
  for (let i = 0; i + 3 < all.length; i += 3) {
    const [a, b, c, d] = all.slice(i, i + 4).map((p) => p[1])
    for (let t = 0; t <= 1; t += 0.05) {
      const u = 1 - t
      out.push({
        piece: i / 3,
        y: u ** 3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t ** 3 * d,
      })
    }
  }
  return out
}

const spiky = [5, 5, 40, 3, 3, 3, 38, 0, 12, 13].map((y, i) => ({ x: i * 10, y }))
const path = curve(spiky)
ok(
  'the curve goes through every reading',
  spiky.every((p) => pairs(path).some(([x, y]) => x === p.x && y === p.y)),
)
ok(
  'and between two readings never leaves the heights they are at',
  heights(path).every(({ piece, y }) => {
    const [a, b] = [spiky[piece].y, spiky[piece + 1].y]
    return y >= Math.min(a, b) - 0.06 && y <= Math.max(a, b) + 0.06
  }),
)
ok('two readings on one day do not break it', !/NaN|Infinity/.test(curve([{ x: 0, y: 1 }, { x: 0, y: 9 }, { x: 5, y: 3 }]))) // prettier-ignore

// ── a stored colour on a dark card ───────────────────────────────────

const { shownColor } = colors
check(
  'a deep colour is lifted by as much as the theme says',
  shownColor('#0369a1'),
  'color-mix(in oklab, #0369a1, #fff var(--color-lift))',
)
check('a bright one is left alone', shownColor('#f59e0b'), '#f59e0b')
check('a token has a value in each theme already', shownColor('var(--app-todo)'), 'var(--app-todo)')
check('and nothing stored is nothing drawn', shownColor(''), '')

await close()
finish('cards-drawn')
