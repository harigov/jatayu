// `lib/meetings/left-out.ts`: the steps from a meeting that were not suggested
// as tasks. They are never hidden while they can still be made, and nothing is
// shown once there are none.

import { load, makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()

const { module: m, close } = await load('/src/lib/meetings/left-out.ts')

const step = (id, over = {}) => ({ id, words: `step ${id}`, lineText: '', ...over })

check(
  'those not made, in the notes’ order',
  m.stillLeft([step(3), step(1), step(2, { made: 't-1' })]).map((s) => s.id),
  [1, 3],
)
check('the line counts them', m.leftHeading([step(1), step(2)]), 'Left in the notes (2)')
check('none left, no line', m.leftHeading(m.stillLeft([step(1, { made: 't-1' })])), null)

await close()
finish('left-out')
