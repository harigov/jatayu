// Behaviour checks for the infographic helpers: which card is an
// infographic, where its page is served from, and how tall its frame may be.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const {
  modules: [info],
  close,
} = await load(['/src/lib/assistant/infographic.ts'])
const { frameHeight, infographicOf, pagePath } = info

const card = (name, state, files) => ({ name, state, files })

assert.deepEqual(infographicOf(card('draw_infographic', 'done', ['png', 'html'])), {
  still: 'png',
  page: 'html',
})
assert.equal(infographicOf(card('draw_infographic', 'failed', ['png', 'html'])), null)
assert.equal(infographicOf(card('draw_infographic', 'done', ['png'])), null)
assert.equal(infographicOf(card('draw_illustration', 'done', ['a', 'b'])), null)

assert.equal(pagePath('abc'), 'page/abc')
assert.equal(pagePath('abc', 'x y'), 'page/abc?v=x%20y')

assert.equal(frameHeight(50), 120)
assert.equal(frameHeight(5000), 1600)
assert.equal(frameHeight(400.4), 400)
assert.equal(frameHeight('400'), null)
assert.equal(frameHeight(NaN), null)

await close()
console.log('infographic: all checks passed')
