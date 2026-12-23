// The shortcut table as a whole (`lib/shell/shortcuts.svelte.ts`).
//
// Every key is a row, and there are enough rows that two for one key, or a
// button naming a row that was renamed, are found by nobody: the second never
// fires and the tooltip only stops showing a key. The rules are in
// docs/plans/consistency.md, under Keys.

import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    querySelectorAll: () => [],
    activeElement: null,
    body: {},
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

const { modules, close } = await load(
  [
    '/src/lib/shell/shortcuts.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/ui/keys.ts',
    '/src/lib/apps.ts',
    '/src/lib/editor/editor-keys.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/ui/undo.svelte.ts',
  ],
  { svelte: true },
)
const [
  { ACTIONS, GROUPS, applicableActions },
  { app },
  { sequence },
  { BAR_ORDER },
  { EDITOR_KEYS, SCREEN_KEYS },
  { notify },
  { undo },
] = modules
await app.start()

const problems = []
const keyed = ACTIONS.filter((a) => a.keys !== undefined)
const spell = (b) => sequence(b.keys).join(' ')

// ── One key, one meaning, in any one place ────────────────────────────

for (const section of [...BAR_ORDER, 'assistant']) {
  app.section = section
  const held = new Map()
  for (const row of applicableActions()) {
    if (row.keys === undefined) continue
    const other = held.get(spell(row))
    if (other)
      problems.push(`${section}: ${spell(row)} is both "${other.label}" and "${row.label}"`)
    else held.set(spell(row), row)
  }
  // "g" is a beginning: a row on the bare letter would never let a second one
  // be typed.
  for (const keys of held.keys())
    for (const longer of held.keys())
      if (longer.startsWith(`${keys} `)) problems.push(`${section}: ${keys} hides ${longer}`)
}

// ── A letter that means one kind of thing everywhere ──────────────────

const MEANS = {
  j: /^(Next|The next)/,
  k: /^(Previous|The previous)/,
  t: /today|this month/i,
}
for (const [key, words] of Object.entries(MEANS))
  for (const row of keyed)
    if (spell(row) === key && !words.test(row.label))
      problems.push(`${key} in ${row.group} is "${row.label}"`)

// ── What a button names is there ──────────────────────────────────────

const ids = new Set(
  [
    ...ACTIONS.map((a) => a.id),
    ...EDITOR_KEYS.map((k) => k.id),
    ...Object.keys(SCREEN_KEYS),
  ].filter(Boolean),
)
const src = fileURLToPath(new URL('../src', import.meta.url))
for (const file of readdirSync(src, { recursive: true })) {
  if (!/\.(svelte|ts)$/.test(file)) continue
  const source = readFileSync(join(src, file), 'utf8')
  for (const m of source.matchAll(
    /(?:data-shortcut|\bshortcut)(?:="|: ')([a-z]+:[a-z0-9:\- ]+)["']/g,
  ))
    for (const id of m[1].split(' '))
      if (!ids.has(id)) problems.push(`${file} names ${id}, which is no row`)
}

for (const row of ACTIONS)
  if (!GROUPS.includes(row.group)) problems.push(`"${row.label}" is under ${row.group}`)

if (process.argv.includes('--list')) console.log(problems.join('\n'))
assert.deepEqual(problems, [])

// ── Z takes back the last thing done, wherever its Undo is ────────────

{
  const took = []
  const clock = Date.now
  let now = clock()
  Date.now = () => now
  const toast = (title) =>
    notify.info(title, { action: { label: 'Undo', run: () => took.push(title) } })
  toast('ticked a task')
  now += 10
  undo.offer('archived', async () => took.push('archived'))
  now += 10
  toast('ticked another')
  const z = ACTIONS.find((a) => a.id === 'app:undo')
  for (let presses = 0; presses < 3; presses++) z.run()
  assert.deepEqual(took, ['ticked another', 'archived', 'ticked a task'])
  assert.equal(z.when(), false, 'nothing left to take back')
  Date.now = clock
}

console.log('shortcuts: ok')
await close()
// `app.start()` arms a poll that is meant to run for as long as the window does.
process.exit(0)
