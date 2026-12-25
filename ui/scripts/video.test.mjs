// Behaviour checks for videos: which address is one, where it plays, which
// lines of a note have a player under them, and what is asked about them.
//
// The address matters most. It is what a frame is pointed at, and part of it
// came from a search result or was typed by a stranger, so anything but a
// video's id must not get in.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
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
// As in the app's own window, whose addresses these are.
globalThis.__TAURI_INTERNALS__ = {
  invoke: async () => null,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
}

const {
  modules: [youtube, page, lines],
  close,
} = await load([
  '/src/lib/video/youtube.ts',
  '/src/lib/video/player-page.ts',
  '/src/lib/editor/video-links.ts',
])
const { MAX_VIDEOS, videoAt, videosIn, watchUrl } = youtube
const { lengthOf, playerUrl } = page
const ID = 'Q9NqGd7464U'

// ── a video's address ───────────────────────────────────────────────

// One table for both languages: `video_at` in Rust is held to it too.
const table = new URL(
  '../../crates/jatayu-core/tests/fixtures/video-addresses.json',
  import.meta.url,
)
for (const { address, id, start } of JSON.parse(readFileSync(table, 'utf8'))) {
  assert.deepEqual(videoAt(address), id && { id, start }, address)
}
assert.equal(watchUrl({ id: ID, start: null }), `https://www.youtube.com/watch?v=${ID}`)
assert.equal(watchUrl({ id: ID, start: 90 }), `https://www.youtube.com/watch?v=${ID}&t=90s`)

// ── the videos in a plain text ──────────────────────────────────────

const other = 'eQYVnOWlIZI'
assert.deepEqual(
  videosIn(`Watch (https://youtu.be/${ID}), then https://youtu.be/${other}?t=9.
    And https://www.youtube.com/watch?v=${ID} again, <https://example.com/watch?v=${ID}>`),
  [
    { id: ID, start: null },
    { id: other, start: 9 },
  ],
)
for (const none of ['', null, undefined, 'youtube', 'see youtube.com', 'https://youtu.be/short']) {
  assert.deepEqual(videosIn(none), [], String(none))
}
const many = Array.from({ length: 9 }, (_, i) => `https://youtu.be/aaaaaaaaaa${i}`).join(' ')
assert.equal(videosIn(many).length, MAX_VIDEOS)

// ── where it plays ──────────────────────────────────────────────────

const video = (id, more = {}) => ({ provider: 'youtube', id, ...more })

// The app's own page, which its policy lets it frame, and the video after the
// `#`, which a browser never sends. The page takes that much and no more.
const [PLAYER, asked] = playerUrl(video(ID, { start: 90 })).split('#')
assert.equal(PLAYER, 'jatayu://video/')
assert.equal(asked, `youtube=${ID}&start=90`)
assert.equal(playerUrl(video(ID)), `${PLAYER}#youtube=${ID}`)
assert.equal(playerUrl(video(ID, { start: 0 })), `${PLAYER}#youtube=${ID}`)
const served = readFileSync(
  new URL('../../crates/jatayu-server/src/routes/video.html', import.meta.url),
  'utf8',
)
const takes = new RegExp(/= \/(\^#.*\$)\/\.exec\(location\.hash\)/.exec(served)[1])
assert.ok(takes.test(`#${asked}`) && takes.test(`#youtube=${ID}`))
for (const more of [`${asked}&said=more`, `youtube=${ID}x`, `youtube=${ID}&start=0`, 'youtube=']) {
  assert.ok(!takes.test(`#${more}`), more)
}
for (const bad of [
  '',
  'short',
  `${ID}x`,
  `${ID}\n`,
  'a/../../bcde',
  'a&start=9xx',
  '"><script>x',
]) {
  assert.equal(playerUrl(video(bad)), null, JSON.stringify(bad))
}
// A player added by a newer version is a link here, not a broken frame.
assert.equal(playerUrl({ provider: 'peertube', id: ID }), null)
assert.equal(playerUrl(null), null)
assert.equal(playerUrl(undefined), null)

assert.equal(lengthOf(video(ID, { seconds: 78 })), '1:18')
assert.equal(lengthOf(video(ID, { seconds: 3723 })), '1:02:03')
assert.equal(lengthOf(video(ID)), '')
assert.equal(lengthOf(null), '')

// ── the lines of a note ─────────────────────────────────────────────

const { Schema } = await import('@tiptap/pm/model')
const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: { group: 'block', content: 'inline*' },
    heading: { group: 'block', content: 'inline*' },
    text: { group: 'inline' },
    hardBreak: { group: 'inline', inline: true },
  },
  marks: { link: { attrs: { href: {} } }, bold: {} },
})
const text = (words, href, ...marks) =>
  schema.text(words, [...(href ? [schema.mark('link', { href })] : []), ...marks])
const line = (...children) => schema.node('paragraph', null, children)
const address = `https://youtu.be/${ID}`
const found = { at: { id: ID, start: null }, title: '' }

assert.deepEqual(lines.videoLine(line(text(address, address))), found)
assert.deepEqual(lines.videoLine(line(text(` ${address} `))), found, 'typed, and not yet a link')
assert.deepEqual(
  lines.videoLine(line(text('How to tie ', address), text('it', address, schema.mark('bold')))),
  { ...found, title: 'How to tie it' },
  'named by its own words',
)
for (const [why, node] of [
  ['a sentence with a link in it', line(text('See '), text('this', address))],
  ['two videos on a line', line(text('one', address), text('two', `https://youtu.be/${other}`))],
  ['a link to somewhere else', line(text('a page', 'https://example.com/'))],
  ['words that name a video and link elsewhere', line(text(address, 'https://example.com/'))],
  ['a line with a break in it', line(text(address, address), schema.node('hardBreak'))],
  ['an empty line', line()],
  ['a heading', schema.node('heading', null, [text(address, address)])],
]) {
  assert.equal(lines.videoLine(node), null, why)
}

await close()

// ── what is asked about a video ─────────────────────────────────────

const cards = await load(['/src/lib/video/cards.svelte.ts', '/src/lib/api.ts'], {
  svelte: true,
})
const [{ videoCards }, { api }] = cards.modules
const at = { id: ID, start: 30 }
const tried = []
api.videoCard = async (url) => {
  tried.push(url)
  throw new Error('too many questions')
}
await videoCards.ask(at)
await videoCards.ask({ ...at })
assert.deepEqual(tried, [`https://www.youtube.com/watch?v=${ID}`], 'not again with the next key')
assert.equal(videoCards.of(at, 'The bowline').title, 'The bowline', 'and it plays all the same')
assert.equal(videoCards.of(at).video.start, 30)

const kept = { id: other, start: null }
api.videoCard = async (url) => ({ url, title: 'A knot', site: 'YouTube', by: '', note: '' })
await videoCards.ask(kept)
assert.equal(videoCards.of(kept), null, 'one its owner keeps on YouTube has no player here')

await cards.close()
console.log('video: all checks passed')
