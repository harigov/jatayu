// The action pane: what is drawn and what goes in the ⋯ (`action-pane.ts`),
// and that nothing in the app draws a strip of actions of its own.

import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { module: m, close } = await load('/src/lib/ui/action-pane.ts')
const { check, finish } = makeCheck()

const act = (id) => ({ id, label: id, icon: 'trash', run: () => {} })
const spec = {
  main: act('main'),
  listen: act('listen'),
  voice: act('voice'),
  actions: [act('a'), false, act('b'), act('c'), act('d')],
}
const ids = (list) => list.map((a) => a.id).join(' ')

// Few beside the main one: three on a phone, listening and speaking among them.
check('a phone', ids(m.fitPane(spec, 304).shown), 'a')
check('the rest are kept', ids(m.fitPane(spec, 304).rest), 'b c d')
check(
  'a slot with nothing in it is not drawn, and leaves its place',
  ids(m.fitPane({ ...spec, listen: undefined }, 304).shown),
  'a b',
)
check('no room at all loses nothing', ids(m.fitPane(spec, 0).rest), 'a b c d')
check('a desktop has a few more', ids(m.fitPane(spec, 700).shown), 'a b c')
check(
  'what deletes is never a press away',
  ids(m.fitPane({ actions: [{ ...act('bin'), danger: true }, act('a')] }, 700).shown),
  'a',
)
check(
  'and is last in the menu',
  ids(m.fitPane({ actions: [{ ...act('bin'), danger: true }, act('a')] }, 0).rest),
  'a bin',
)
check(
  'a word beside the main one takes room from the rest',
  ids(
    m.fitPane({ ...spec, voice: null, main: { ...act('main'), word: 'Join the call' } }, 304).shown,
  ),
  'a',
)
check(
  'a short name beside them is read whole before a second icon is drawn',
  ids(m.fitPane({ ...spec, voice: null, title: 'Movie' }, 304, true).shown),
  'a',
)

const rows = m.paneMenu(
  {
    ...spec,
    more: () => [
      { label: 'a', run() {} },
      { label: 'other', run() {} },
    ],
  },
  [act('d')],
)
check(
  'the ⋯ has what did not fit and the rest, without repeats',
  rows.filter((r) => r.label).map((r) => r.label),
  ['d', 'other'],
)

// One strip in the app. These three are not about an open item: formatting
// what is being typed, and the controls of a full-screen picture.
const ALLOWED = new Set([
  'ui/ActionPane.svelte',
  'ui/ListBar.svelte',
  'editor/Toolbar.svelte',
  'files/FileViewer.svelte',
])
const here = join(dirname(fileURLToPath(import.meta.url)), '../src/components')
const strays = readdirSync(here, { recursive: true })
  .map((f) => f.replaceAll('\\', '/'))
  .filter((f) => f.endsWith('.svelte') && !ALLOWED.has(f))
  .filter((f) => /role="toolbar"/.test(readFileSync(join(here, f), 'utf8')))
check('a toolbar of its own: use ActionPane (docs/mobile.md, "The action pane")', strays, [])

await close()
finish('action-pane')
