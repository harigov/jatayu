// The sentences of the two offers about the files folder -- see
// `src/lib/files/offers.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: offers, close } = await load('/src/lib/files/offers.ts')
const { stillPlain, trashedPlain, sealingLine, readingOffer } = offers

assert.equal(
  stillPlain(12, 'journal'),
  '12 photos and files in your journal are still ordinary files in your folder.',
)
assert.equal(
  stillPlain(1, 'notes'),
  '1 photo or file in your notes is still an ordinary file in your folder.',
)
assert.equal(
  trashedPlain(2, 30),
  '2 files that aren’t encrypted are in Recently deleted, deleted for good within 30 days.',
)
assert.equal(
  trashedPlain(1, 0),
  '1 file that isn’t encrypted is in Recently deleted, kept until you empty it.',
)

assert.equal(sealingLine(null), null)
assert.equal(
  sealingLine({ running: true, total: 5, done: 2, missing: 0, failed: 0 }),
  'Encrypting: 2 of 5 done…',
)
assert.equal(
  sealingLine({ running: false, total: 4, done: 2, missing: 1, failed: 1 }),
  '2 encrypted. 1 not found in your Files folder. 1 couldn’t be encrypted.',
)

// Asked only when something set up could read something that is there.
const openAi = { local: false, endpoint: 'https://api.openai.com/v1' }
const here = { local: true, endpoint: '' }
const both = { pictures: true, recordings: true }
assert.equal(readingOffer({ pictures: null, recordings: null }, both, 'this computer'), null)
assert.equal(
  readingOffer({ pictures: openAi, recordings: null }, { pictures: false, recordings: true }, 'x'),
  null,
)
assert.deepEqual(readingOffer({ pictures: openAi, recordings: null }, both, 'this computer'), {
  pictures: true,
  recordings: false,
  body: 'OpenAI would read each one in your Files folder, once. Encrypted files are never sent by themselves.',
})
assert.equal(
  readingOffer({ pictures: here, recordings: here }, both, 'this computer').body,
  'This computer would read each one in your Files folder, once. Encrypted files are never sent by themselves.',
)
assert.equal(
  readingOffer({ pictures: openAi, recordings: here }, both, 'this computer').body,
  'OpenAI would read each picture in your Files folder and this computer each recording, once. Encrypted files are never sent by themselves.',
)

await close()
console.log('files offers: all checks passed')
