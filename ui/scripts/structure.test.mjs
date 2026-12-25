// Where an interface file goes, and what the shared parts may lean on.
//
// `src/components` and `src/lib` have the same folders: one for each app and
// each subject (`mail`, `goals`, `player`), and `ui`, the library of parts
// every screen is built from. A component is in the folder of the app that
// draws it, and its rules (`x.ts`) and its store (`x.svelte.ts`) are in the
// folder of the same name under `lib`. This fails when a file is put beside
// the folders rather than in one, and when a shared part starts to know about
// one app: a part that does belongs in that app, or should take what it needs
// as a prop. See "Where interface files go" in docs/plans/adding-things.md.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, normalize, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const src = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')
const slashed = (path) => path.replaceAll('\\', '/')
const isFile = (path) => statSync(path).isFile()

/** What every folder may import, and so what is not in one: the application
 *  itself, the door to the service, and the words and marks used everywhere. */
const CORE = [
  'api.ts',
  'apps.ts',
  'colors.ts',
  'errors.ts',
  'format.ts',
  'icons.ts',
  'live-apply.ts',
  'live.svelte.ts',
  'locale.ts',
  'platform.ts',
  'prefs.ts',
  'state.svelte.ts',
  'symbols.ts',
  'time.ts',
  'today.svelte.ts',
  'types.ts',
  'views.svelte.ts',
  'web.ts',
]

/** The shared parts that know about a subject today, and why. */
const EXCEPT = {
  'components/ui/ActionPane.svelte': {
    'lib/assistant/agent': 'every pane offers to ask the assistant about what is open',
  },
  'lib/ui/action-pane.svelte.ts': {
    'lib/assistant/agent': 'the pane makes room for the conversation',
    'lib/voice/voice': 'and for a voice one',
  },
  'lib/ui/date-words.ts': {
    'lib/todo/quickadd': 'the words for a day are the ones a task is typed with',
  },
  'lib/ui/panels.svelte.ts': {
    'lib/settings/settings-map': 'opening Settings on a page',
    'lib/shell/appwindow': 'an app that has a window of its own',
  },
  'lib/ui/notify.svelte.ts': {
    'lib/shell/open-address': 'pressing a notification opens what it is about',
  },
}

const loose = readdirSync(join(src, 'components')).filter((f) => isFile(join(src, 'components', f)))
check('every component is in a folder (its app, or ui/)', loose, [])

const beside = readdirSync(join(src, 'lib')).filter((f) => isFile(join(src, 'lib', f)))
check(
  'a new file in lib goes in the folder of its app or subject',
  beside.filter((f) => !CORE.includes(f)),
  [],
)
check(
  'and CORE lists only what is there',
  CORE.filter((f) => !beside.includes(f)),
  [],
)

const under = (folder) =>
  readdirSync(join(src, folder), { recursive: true })
    .map((f) => `${folder}/${slashed(f)}`)
    .filter((f) => isFile(join(src, f)))
const components = under('components')
const lib = under('lib')
check('the walk found the interface', components.length > 300 && lib.length > 200, true)
check(
  'a component is named as it is written in markup: PascalCase.svelte',
  components.filter((f) => f.endsWith('.svelte') && !/\/[A-Z][A-Za-z0-9]*\.svelte$/.test(f)),
  [],
)
check(
  'a module is kebab-case: x.ts for rules, x.svelte.ts for a store',
  lib.filter((f) => !f.endsWith('.json') && !/\/[a-z0-9]+(-[a-z0-9]+)*(\.svelte)?\.ts$/.test(f)),
  [],
)

const IMPORT = /\b(?:from|import)\s*\(?\s*['"](\.[^'"]+)['"]/g
const allowed = (path) =>
  /^(components|lib)\/ui\//.test(path) ||
  /^lib\/store\//.test(path) ||
  // Whether this is a phone, which half the parts draw themselves by.
  path === 'lib/phone/phone.svelte' ||
  CORE.some((f) => `lib/${f}` === `${path}.ts`)
const strays = []
const used = new Set()
for (const file of [...components, ...lib].filter((f) => /^(components|lib)\/ui\//.test(f))) {
  for (const [, spec] of readFileSync(join(src, file), 'utf8').matchAll(IMPORT)) {
    const path = slashed(relative(src, normalize(join(src, dirname(file), spec))))
    if (allowed(path)) continue
    const why = EXCEPT[file]?.[path.replace(/\.svelte$/, '')]
    if (why) used.add(`${file} ${path.replace(/\.svelte$/, '')}`)
    else strays.push(`${file} imports ${path}`)
  }
}
check('a shared part knows no app', strays, [])
check(
  'and every exception is still needed',
  Object.entries(EXCEPT)
    .flatMap(([file, paths]) => Object.keys(paths).map((path) => `${file} ${path}`))
    .filter((e) => !used.has(e)),
  [],
)

// The one part of the pair that is easy to get wrong when an app is added.
const subjects = (folder) =>
  readdirSync(join(src, folder)).filter((f) => !isFile(join(src, folder, f)))
const NO_PAIR = {
  components: ['interview'],
  lib: [
    'api',
    'audio',
    'generated',
    'mock',
    'models',
    'notices',
    'phone',
    'store',
    'types',
    'voice',
  ],
}
check(
  'components and lib have the same folders',
  [
    ...subjects('components').filter(
      (f) => !NO_PAIR.components.includes(f) && !existsSync(join(src, 'lib', f)),
    ),
    ...subjects('lib').filter(
      (f) => !NO_PAIR.lib.includes(f) && !existsSync(join(src, 'components', f)),
    ),
  ],
  [],
)

finish('structure')
