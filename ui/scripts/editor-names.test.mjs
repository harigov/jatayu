// The editor's nodes and marks are the ones written down.
//
// A stored note is made of them, so a new one is a change to what is sealed
// and raises the schema version, as a new field does. This holds
// `crates/jatayu-core/schema/shapes.json` to what `RichText.svelte` registers;
// `crates/jatayu-store-sql/tests/shapes.rs` holds that file to the version.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { componentFile, load, stubBrowser } from './harness.mjs'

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

// What the editor registers that adds no node or mark to a document.
const WITHOUT_NAMES = [
  'Placeholder',
  'Typography',
  'CharacterCount',
  'VideoLinks',
  'MarkdownClipboard',
]
// What adds them, and so is built into the schema below.
const WITH_NAMES = [
  'StarterKit',
  'Link',
  'Underline',
  'Highlight',
  'TaskList',
  'TaskItem',
  'TableKit',
  'Media',
]

const source = readFileSync(componentFile('RichText.svelte'), 'utf8')
const list = source.match(/\n( +)extensions: \[\n([\s\S]*?)\n\1\],/)
assert.ok(list, 'RichText.svelte lists its extensions')
const registered = [...list[2].matchAll(new RegExp(`^${list[1]}  ([A-Z]\\w*)`, 'gm'))].map(
  (m) => m[1],
)
assert.deepEqual(
  registered.filter((name) => !WITHOUT_NAMES.includes(name)).sort(),
  [...WITH_NAMES].sort(),
  'RichText.svelte registers an extension this test does not know: add it here',
)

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

const written = JSON.parse(
  readFileSync(
    new URL('../../crates/jatayu-core/schema/shapes.json', import.meta.url),
    'utf8',
  ),
)
const why =
  'the editor’s names changed: update crates/jatayu-core/src/editor_names.rs, ' +
  'raise SCHEMA_VERSION, then UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes'
assert.deepEqual(Object.keys(schema.nodes).sort(), written.editor.nodes, why)
assert.deepEqual(Object.keys(schema.marks).sort(), written.editor.marks, why)

await close()
console.log('editor names: ok')
