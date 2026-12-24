// `lib/ui/figure.ts`: a formatted figure taken apart so its units can be drawn
// small, and the note for how a reading moved. Neither throws when wrong: a
// unit left in the number is only a figure that looks clumsy, and a change
// drawn for a difference that rounds away is only a note that is untrue.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: f, close } = await load('/src/lib/ui/figure.ts')
const { figureRuns, changeNote } = f

assert.deepEqual(figureRuns('62 bpm'), [{ num: '62', unit: 'bpm' }])
assert.deepEqual(figureRuns('8,432 steps'), [{ num: '8,432', unit: 'steps' }])
assert.deepEqual(figureRuns('122/78 mmHg'), [{ num: '122/78', unit: 'mmHg' }])
assert.deepEqual(figureRuns('15 breaths/min'), [{ num: '15', unit: 'breaths/min' }])
assert.deepEqual(figureRuns('38.3 mL/kg/min'), [{ num: '38.3', unit: 'mL/kg/min' }])
assert.deepEqual(figureRuns('97 %'), [{ num: '97', unit: '%' }])
// A duration is a number and a unit twice.
assert.deepEqual(figureRuns('6 h 06 min'), [
  { num: '6', unit: 'h' },
  { num: '06', unit: 'min' },
])
assert.deepEqual(figureRuns('45 min'), [{ num: '45', unit: 'min' }])
// No unit, and no number at all, come back as they were.
assert.deepEqual(figureRuns('88'), [{ num: '88', unit: '' }])
assert.deepEqual(figureRuns('—'), [{ num: '—', unit: '' }])
assert.deepEqual(figureRuns('No readings yet'), [{ num: 'No readings yet', unit: '' }])
assert.deepEqual(figureRuns(''), [{ num: '', unit: '' }])

// Steady when the two read the same as drawn, even if the raw values differ.
assert.equal(changeNote(31.2, 30.8, '31 ms', '31 ms'), 'steady')
assert.equal(changeNote(62, 62, '62 bpm', '62 bpm'), 'steady')
assert.equal(changeNote(31, 33, '31 ms', '33 ms'), '↓ down from 33')
assert.equal(changeNote(80.4, 80.5, '80.4 kg', '80.5 kg'), 'steady')
// A duration has two units, and is said whole.
assert.equal(changeNote(400, 366, '6 h 40 min', '6 h 06 min'), '↑ up from 6 h 06 min')
assert.equal(changeNote(60, 45, '1 h', '45 min'), '↑ up from 45 min')
assert.equal(changeNote(64, 62, '64 bpm', '62 bpm'), '↑ up from 62')
// Nothing before it, nothing to say.
assert.equal(changeNote(64, null, '64 bpm', ''), '')
assert.equal(changeNote(64, undefined, '64 bpm', ''), '')

await close()
console.log('figure ok')
