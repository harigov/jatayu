// Behaviour checks for the links and videos the assistant shows: which is
// which, and what a card says under its title. Where a video plays, and which
// address is one: `video.test.mjs`.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

globalThis.addEventListener ??= () => {}
stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
})

const {
  modules: [links],
  close,
} = await load(['/src/lib/assistant/links.ts'])
const { linkFacts, priceText, sortLinks } = links

const youtube = (id, more = {}) => ({ provider: 'youtube', id, ...more })
const ID = 'Q9NqGd7464U'

// ── what a card says ────────────────────────────────────────────────

assert.match(priceText({ amount: '24.90', currency: 'USD' }), /24\.90/)
assert.match(priceText({ amount: '165', currency: 'USD' }), /165$/)
assert.equal(priceText({ amount: '12', currency: 'not one' }), '12 not one')
for (const none of [
  null,
  undefined,
  { amount: '', currency: 'USD' },
  { amount: '0', currency: 'USD' },
]) {
  assert.equal(priceText(none), '')
}

const page = { url: 'https://shop.example/pan', title: 'A pan', site: 'shop.example' }
assert.equal(linkFacts(page), 'shop.example', 'where it goes is always said')
assert.match(
  linkFacts({ ...page, price: { amount: '165', currency: 'USD' } }),
  /165 · shop\.example$/,
)
const watch = {
  url: 'https://www.youtube.com/watch?v=x',
  title: 'V',
  site: 'YouTube',
  by: 'Howcast',
}
assert.equal(linkFacts(watch), 'Howcast · YouTube')

// ── which is which ──────────────────────────────────────────────────

// A video its owner keeps on YouTube has no player, and is drawn as a page.
const plays = { ...watch, video: youtube(ID) }
assert.deepEqual(sortLinks([page, plays, watch]), { videos: [plays], pages: [page, watch] })
assert.deepEqual(sortLinks([]), { videos: [], pages: [] })

await close()
console.log('links: all checks passed')
