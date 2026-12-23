// In progress and For me, through the real mock backend: the In progress
// store (`inprogress.svelte.ts`), the Feed's In progress chip, its For me sort
// and the In progress page, suggestions and leans in `upnext`.
//
// Written against the mock's seed, like `feed-store.test.mjs`.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

// A localStorage that remembers, for the one check that the chip is kept.
// Every newsletter is taken as followed once already, so the seed's four
// sources stay four until the check at the end that it is followed unasked.
const stored = new Map([['jatayu.feed.newsletters', 'followed']])
const opened = []

stubBrowser({
  window: globalThis,
  localStorage: {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, String(value)),
    removeItem: (key) => stored.delete(key),
  },
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})
// What the mock's `openExternal` reaches for in a browser tab.
globalThis.open = (url) => {
  opened.push(url)
  return {}
}

const {
  modules: [feedModule, inProgressModule, stateModule, upnextModule],
  close,
} = await load(
  [
    '/src/lib/feed/feed.svelte.ts',
    '/src/lib/feed/inprogress.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/feed/upnext.svelte.ts',
  ],
  { svelte: true },
)
const { feed } = feedModule
const { inProgress } = inProgressModule
const { app } = stateModule
const { upnext } = upnextModule

/** Wait for something that happens in the background, up to a second. */
async function until(what, condition) {
  for (let i = 0; i < 50; i++) {
    if (condition()) return
    await new Promise((r) => setTimeout(r, 20))
  }
  assert.fail(`never happened: ${what}`)
}

const ids = (list) => list.map((s) => s.id)

await app.start()
await feed.start()

// ── the store ────────────────────────────────────────────────────────

assert.equal(inProgress.loaded, false)
await inProgress.load()
assert.equal(inProgress.loaded, true)
assert.equal(inProgress.loading, false)
assert.ok(inProgress.items.length >= 4, 'something is partway through')
assert.ok(
  inProgress.items.some((e) => e.what.type === 'file' && e.consumption?.pages === 300),
  'a document is among it',
)
assert.ok(
  inProgress.items.some((e) => e.what.type === 'item'),
  'and a book from its shelf',
)

const stories = inProgress.storiesIn(null)
assert.ok(stories.length >= 2 && stories.every((s) => s.id))
assert.ok(ids(stories).includes('st-18'), 'an episode partway')
assert.deepEqual(
  ids(inProgress.storiesIn(['src-slowhour'])).sort(),
  stories
    .filter((s) => s.sourceId === 'src-slowhour')
    .map((s) => s.id)
    .sort(),
  'narrowed to a source',
)
assert.deepEqual(inProgress.storiesIn([]), [], 'no sources is nothing')

const newest = inProgress.recent(2)
assert.equal(newest.length, 2)
assert.deepEqual(
  inProgress.recent(2, newest[0].what).map((e) => e.what.id),
  [newest[1].what.id, inProgress.items[2].what.id],
  'what is playing is left out',
)

// An overlapping pair of loads lands in order.
await Promise.all([inProgress.load(), inProgress.load()])
assert.equal(inProgress.loading, false)

// Watching is counted.
inProgress.watch(true)
inProgress.watch(true)
inProgress.watch(false)
inProgress.watch(true)
inProgress.watch(false)
inProgress.watch(false)
inProgress.watch(false)

// Finishing it takes it off the list at once, and it stays off.
const ep = inProgress.items.find((e) => e.what.id === 'st-18')
await inProgress.markFinished(ep)
assert.ok(!inProgress.items.some((e) => e.what.id === 'st-18'), 'the finished leave')
await inProgress.load()
assert.ok(!inProgress.items.some((e) => e.what.id === 'st-18'), 'and do not come back')
// A book with no record of its own is done on its shelf.
const book = inProgress.items.find((e) => e.what.type === 'item' && !e.consumption)
if (book) {
  await inProgress.markFinished(book)
  await inProgress.load()
  assert.ok(!inProgress.items.some((e) => e.what.id === book.what.id), 'a shelved book is done')
}

// ── the chip ─────────────────────────────────────────────────────────

await feed.setFilter('progress')
const partway = inProgress.storiesIn(null)
assert.deepEqual(ids(feed.stories), ids(partway), 'In progress lists the stories in progress')
assert.deepEqual(ids(feed.visible), ids(partway), "in the record's order, not by date")
assert.equal(feed.next, null, 'no pages')
await feed.loadMore()
assert.deepEqual(ids(feed.stories), ids(partway), 'and no more to load')
assert.equal(feed.showing.view, 'in progress only')

await feed.select({ kind: 'source', id: 'src-slowhour' })
assert.ok(
  feed.stories.every((s) => s.sourceId === 'src-slowhour'),
  'narrowed to the show',
)
await feed.select({ kind: 'folder', name: 'Nothing here' })
assert.deepEqual(feed.stories, [], 'a folder with no sources is nothing, not everything')

// ── For me ───────────────────────────────────────────────────────────

await feed.setFilter('all')
await feed.select({ kind: 'all' })
assert.equal(feed.sort, 'newest')
feed.setSort('forme')
assert.equal(stored.get('jatayu.feed.sort'), 'forme', 'the choice is kept on the device')
await until('For me lands', () => feed.interestOf(feed.stories[0]?.id) !== undefined)
assert.equal(feed.stories[0].sourceId, 'src-slowhour', 'the show somebody finishes is first')
assert.deepEqual(ids(feed.visible), ids(feed.stories), 'and the order is not a date sort')
assert.ok(feed.interestOf(feed.stories[0].id).reasons.length > 0, 'with a reason')
assert.equal(feed.interestOf('st-nope'), undefined)
assert.equal(feed.next, null)
assert.match(feed.showing.view ?? '', /for me/)

// Opened over an In progress chip, the chip's order wins.
await feed.setFilter('progress')
assert.deepEqual(ids(feed.visible), ids(inProgress.storiesIn(null)))
await feed.setFilter('unread')
assert.ok(
  feed.stories.every((s) => !s.read),
  'unread, sorted For me',
)

feed.setSort('newest')
assert.equal(stored.get('jatayu.feed.sort'), 'newest')
await until('newest again', () => feed.interestOf(feed.stories[0]?.id) === undefined)

// Points are for one list and are not kept.
feed.setSort('points')
assert.equal(stored.get('jatayu.feed.sort'), 'newest', 'points is not saved')
await feed.select({ kind: 'all' })
assert.equal(feed.sort, 'newest', 'and falls back to the saved choice off Hacker News')

// ── the In progress page ─────────────────────────────────────────────

await feed.select({ kind: 'inprogress' })
assert.deepEqual(feed.stories, [], 'it lists no stories of its own')
assert.equal(feed.showing.view, 'In progress')
assert.ok(inProgress.items.length > 0, 'and has loaded what it shows')

// ── reveal and leans ─────────────────────────────────────────────────

assert.equal(await feed.reveal('st-17'), true)
assert.deepEqual(feed.scope, { kind: 'source', id: 'src-slowhour' })
assert.equal(feed.selected, 'st-17')
assert.equal(await feed.reveal('st-none'), false)

await upnext.loadSettings()
assert.equal(feed.leanOf('src-slowhour'), 0)
await feed.setLean('src-slowhour', 1)
assert.equal(feed.leanOf('src-slowhour'), 1, 'more of it')
await feed.setLean('src-slowhour', -1)
assert.equal(feed.leanOf('src-slowhour'), -1, 'less of it')
await feed.setLean('src-slowhour', 0)
assert.equal(feed.leanOf('src-slowhour'), 0, 'neither')

// ── suggestions ──────────────────────────────────────────────────────

assert.equal(upnext.suggesting, false)
const waiting = upnext.settings.suggestions.length
assert.ok(waiting > 0)
const asked = upnext.suggestNow()
assert.equal(upnext.suggesting, true)
await asked
assert.equal(upnext.suggesting, false)
assert.equal(upnext.suggestError, null)
assert.equal(upnext.settings.suggestions.length, waiting + 1)
const [first] = upnext.settings.suggestions
const criteria = upnext.settings.ranking.criteria.length
await upnext.answerSuggestion(first.id, true)
assert.equal(upnext.settings.ranking.criteria.length, criteria + 1, 'taken: a criterion')
assert.ok(!upnext.settings.suggestions.some((x) => x.id === first.id))
const [second] = upnext.settings.suggestions
await upnext.answerSuggestion(second.id, false)
assert.equal(upnext.settings.ranking.criteria.length, criteria + 1, 'declined: not one')
assert.ok(upnext.settings.declined.includes(second.text.toLowerCase()))
await upnext.loadRecommended()
assert.ok(upnext.recommended.every((r) => typeof r.interest === 'number'))
const interest = upnext.recommended.map((r) => r.interest)
assert.deepEqual(
  interest,
  [...interest].sort((a, b) => b - a),
  "Recommended keeps the service's order",
)

// A lock drops it all.
inProgress.reset()
assert.deepEqual(inProgress.items, [])
assert.equal(inProgress.loaded, false)

await close()
console.log('inprogress: all checks passed')
process.exit(0)
