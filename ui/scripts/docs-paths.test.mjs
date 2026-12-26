// The contributor's guide, docs/plans/adding-things.md, and the patterns in
// AGENTS.md tell people which file to open. A file that moved without them
// sends them to nothing, so every path, test and shared part they name has to
// be there.
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
const guide = readFileSync(join(root, 'docs', 'plans', 'adding-things.md'), 'utf8')
const agents = readFileSync(join(root, 'AGENTS.md'), 'utf8')

/** Where a name in backquotes should be, or null when it is not a path. */
function placeOf(name) {
  // A pattern, a command line, or a path with a gap in it.
  if (/[\s*…<>()]/.test(name)) return null
  if (/^[\w.-]+\.test\.mjs$/.test(name)) return join('ui', 'scripts', name)
  if (/^jatayu-[\w-]+(\/|$)/.test(name)) return join('crates', name)
  if (/^(ui|docs|scripts|crates)\//.test(name)) return name
  return null
}

/** Every file a page names, by the name it gives and where that should be. */
function pathsIn(page) {
  const named = [...new Set([...page.matchAll(/`([^`\n]+)`/g)].map((m) => m[1]))]
  return named.map((name) => [name, placeOf(name)]).filter(([, place]) => place)
}

const paths = pathsIn(guide)
check('the guide names files', paths.length > 40, true)
for (const [name, place] of paths) check(`${name} is there`, existsSync(join(root, place)), true)

const patterns = pathsIn(agents)
check('AGENTS.md names files', patterns.length > 20, true)
for (const [name, place] of patterns) {
  check(`${name}, in AGENTS.md, is there`, existsSync(join(root, place)), true)
}

const links = [...guide.matchAll(/\]\(([^)#:\s]+\.md)\)/g)].map((m) => m[1])
for (const link of new Set(links)) {
  check(`${link} is there`, existsSync(join(root, 'docs', 'plans', link)), true)
}

/** Whether a shared part is in one of the folders shared parts are kept in. */
function isSharedPart(name) {
  return ['ui', 'ui/sidebar', 'settings'].some((folder) =>
    existsSync(join(root, 'ui', 'src', 'components', folder, `${name}.svelte`)),
  )
}

// The table of shared parts, under "Where interface files go".
const parts = guide.slice(
  guide.indexOf('| Need | Part |'),
  guide.indexOf('What each says and which'),
)
for (const [, name] of parts.matchAll(/`([A-Z]\w+)`/g)) {
  check(`the shared part ${name} is there`, isSharedPart(name), true)
}

// The parts and files AGENTS.md names without their folder.
for (const name of ['DetailShell', 'Sheet', 'ActionPane', 'DateField', 'TimeField']) {
  check(`AGENTS.md still names ${name}`, agents.includes(`\`${name}\``), true)
  check(`${name}, in AGENTS.md, is there`, isSharedPart(name), true)
}
for (const [, name] of agents.matchAll(/`([a-z-]+\.ts)`/g)) {
  check(
    `${name}, in AGENTS.md, is there`,
    existsSync(join(root, 'ui', 'src', 'lib', 'store', name)),
    true,
  )
}

finish('docs-paths')
