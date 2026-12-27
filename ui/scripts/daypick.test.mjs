// The arrow keys on a square-a-day chart (`lib/ui/daypick.ts`): a week to a
// column, kept inside the days drawn.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [{ stepDay }],
  close,
} = await load(['/src/lib/ui/daypick.ts'])
const { check, finish } = makeCheck()

const step = (shown, key) => stepDay(shown, key, '2026-01-01', '2026-03-31')

check('left is a week back', step('2026-02-18', 'ArrowLeft'), '2026-02-11')
check('right is a week on', step('2026-02-18', 'ArrowRight'), '2026-02-25')
check('up is a day back', step('2026-03-01', 'ArrowUp'), '2026-02-28')
check('down is a day on', step('2026-02-28', 'ArrowDown'), '2026-03-01')
check('stops at the first day', step('2026-01-03', 'ArrowLeft'), '2026-01-01')
check('stops at the last day', step('2026-03-31', 'ArrowDown'), '2026-03-31')
check('any other key does not move', step('2026-02-18', 'Enter'), null)

await close()
finish('daypick')
