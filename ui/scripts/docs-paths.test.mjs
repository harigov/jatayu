// The contributor's guide, docs/plans/adding-things.md, tells people which
// file to open. A file that moved without it sends them to nothing, so every
// path, test and shared part it names has to be there.
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
const guide = readFileSync(join(root, 'docs', 'plans', 'adding-things.md'), 'utf8')

/** Where a name in backquotes should be, or null when it is not a path. */
function placeOf(name) {
  // A pattern, a command line, or a path with a gap in it.
  if (/[\s*…<>()]/.test(name)) return null
  if (/^[\w.-]+\.test\.mjs$/.test(name)) return join('ui', 'scripts', name)
  if (/^jatayu-[\w-]+(\/|$)/.test(name)) return join('crates', name)
  if (/^(ui|docs|scripts|crates)\//.test(name)) return name
  return null
}

const named = [...new Set([...guide.matchAll(/`([^`\n]+)`/g)].map((m) => m[1]))]
const paths = named.map((name) => [name, placeOf(name)]).filter(([, place]) => place)
check('the guide names files', paths.length > 40, true)
for (const [name, place] of paths) check(`${name} is there`, existsSync(join(root, place)), true)

const links = [...guide.matchAll(/\]\(([^)#:\s]+\.md)\)/g)].map((m) => m[1])
for (const link of new Set(links)) {
  check(`${link} is there`, existsSync(join(root, 'docs', 'plans', link)), true)
}

// The table of shared parts, under "Where interface files go".
const parts = guide.slice(
  guide.indexOf('| Need | Part |'),
  guide.indexOf('What each says and which'),
)
for (const [, name] of parts.matchAll(/`([A-Z]\w+)`/g)) {
  const there = ['ui', 'ui/sidebar', 'settings'].some((folder) =>
    existsSync(join(root, 'ui', 'src', 'components', folder, `${name}.svelte`)),
  )
  check(`the shared part ${name} is there`, there, true)
}

finish('docs-paths')
