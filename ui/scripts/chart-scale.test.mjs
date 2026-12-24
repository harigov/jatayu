// The value axis the health charts share (`lib/ui/chart-scale.ts`).

import { load, makeCheck } from './harness.mjs'

// Figures are written for the reader's locale: fixed, so this reads the same
// everywhere.
Object.defineProperty(globalThis, 'navigator', {
  value: { language: 'en-US' },
  configurable: true,
})

const { module: m, close } = await load('/src/lib/ui/chart-scale.ts')
const { check, finish } = makeCheck()

check(
  'steps are 1, 2, 2.5, 5 or 10 times a power of ten',
  [3, 6, 7.5, 12, 24, 0.3, 3000].map((range) => m.niceStep(range, 3)),
  [1, 2, 2.5, 5, 10, 0.1, 1000],
)
check('nothing to span', [m.niceStep(0, 3), m.niceStep(-4, 3), m.niceStep(NaN, 3)], [1, 1, 1])

check('no more digits than a value means', [1234.56, 45.67, 3.456, 7].map(m.fmt), [
  '1,235',
  '45.7',
  '3.46',
  '7',
])
check('a hair below zero is zero', m.fmt(-1e-12), '0')
check('the axis shortens what is long', [9999, 12_500, -20_000].map(m.tick), [
  '9,999',
  '12.5K',
  '-20K',
])

await close()
finish('chart-scale')
