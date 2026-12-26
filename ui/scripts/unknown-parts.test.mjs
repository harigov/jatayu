// A stored document this editor cannot hold whole is never read back from it.
//
// A newer copy may write a kind of block, a mark or an attribute this one has
// no place for. The editor would show an empty page, or drop the part without
// a word, and the next save would write that over the original.
// `unknown-parts.ts` says which documents those are, and what is shown for
// them instead. The other half matters as much: nothing this application
// writes may be taken for one of them.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load, stubBrowser } from './harness.mjs'

// The media node reaches for the backend, which was written for a browser.
stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
  createObjectURL: () => 'blob:stub',
})

const { modules, close } = await load(
  [
    '/src/lib/editor/unknown-parts.ts',
    '/src/lib/editor/media-node.ts',
    '@tiptap/core',
    '@tiptap/starter-kit',
    '@tiptap/extension-link',
    '@tiptap/extension-underline',
    '@tiptap/extension-highlight',
    '@tiptap/extension-task-list',
    '@tiptap/extension-task-item',
    '@tiptap/extension-table',
  ],
  { svelte: true },
)
const [
  { unknownParts, openDocument },
  { Media },
  { getSchema },
  { default: StarterKit },
  { default: Link },
  { default: Underline },
  { default: Highlight },
  { default: TaskList },
  { default: TaskItem },
  { TableKit },
] = modules

// The nodes and marks `RichText.svelte` has.
const schema = getSchema([
  StarterKit.configure({ heading: { levels: [1, 2, 3] }, link: false, underline: false }),
  Link,
  Underline,
  Highlight,
  TaskList,
  TaskItem.configure({ nested: true }),
  TableKit.configure({ table: { resizable: false } }),
  Media,
])

const doc = (...content) => ({ type: 'doc', content })
const p = (...content) => ({ type: 'paragraph', content })
const text = (t, ...marks) => ({ type: 'text', text: t, ...(marks.length ? { marks } : {}) })

// ── What is written today is whole ────────────────────────────────────

const shared = JSON.parse(
  readFileSync(
    new URL('../../crates/jatayu-core/tests/fixtures/markdown.json', import.meta.url),
    'utf8',
  ),
)
for (const { name, doc: content } of shared.cases) {
  assert.equal(unknownParts(schema, doc(...content)), null, name)
  assert.equal(openDocument(schema, doc(...content)).whole, true, name)
}

// Code sharing its text with other marks is in documents already stored.
const stacked = doc(
  p(
    text(
      'x',
      { type: 'code' },
      { type: 'bold' },
      { type: 'link', attrs: { href: 'https://x.test' } },
    ),
  ),
)
assert.equal(openDocument(schema, stacked).whole, true)

// An attribute with nothing in it says nothing.
assert.equal(unknownParts(schema, doc({ type: 'paragraph', attrs: { tint: null } })), null)

// ── What a newer copy may have written ────────────────────────────────

assert.deepEqual(unknownParts(schema, doc(p(text('a')), { type: 'callout', content: [] })), {
  kind: 'node',
  name: 'callout',
})
assert.deepEqual(unknownParts(schema, doc(p(text('a', { type: 'comment' })))), {
  kind: 'mark',
  name: 'comment',
})
assert.deepEqual(unknownParts(schema, doc({ type: 'media', attrs: { poster: 'x' } })), {
  kind: 'attribute',
  name: 'media.poster',
})
assert.deepEqual(
  unknownParts(schema, doc(p(text('a', { type: 'link', attrs: { preview: true } })))),
  { kind: 'attribute', name: 'link.preview' },
)

// Such a document is shown as its words, a line at a time.
const newer = doc(
  { type: 'heading', attrs: { level: 1 }, content: [text('Trip')] },
  {
    type: 'callout',
    content: [p(text('Bring boots', { type: 'bold' }), { type: 'hardBreak' }, text('and a map'))],
  },
  { type: 'media', attrs: { kind: 'image', caption: 'The hill' } },
)
assert.deepEqual(openDocument(schema, newer), {
  whole: false,
  content: doc(p(text('Trip')), p(text('Bring boots')), p(text('and a map')), p(text('The hill'))),
})
assert.deepEqual(openDocument(schema, doc({ type: 'callout' })).content, doc({ type: 'paragraph' }))

// Known names that still cannot be read are held back the same way.
assert.equal(openDocument(schema, doc(p({ type: 'text' }))).whole, false)

// ── An empty run of text ──────────────────────────────────────────────

// It holds nothing, and ProseMirror refuses the whole document over it.
const blank = doc({ type: 'codeBlock', content: [text('')] }, p(text('after')))
const read = openDocument(schema, blank)
assert.equal(read.whole, true)
assert.equal(read.content.childCount, 2)
assert.equal(read.content.textContent, 'after')
assert.equal(blank.content[0].content.length, 1, 'the stored document is left as it was')

await close()
console.log('unknown-parts: all checks passed')
