// A store that can be emptied has to be emptied when the vault locks.
//
// The lock screen hides what is drawn, not what a store is still holding, and
// nothing else calls `reset()` on a lock: a store that leaves out
// `app.onLock` keeps the last vault's answers until something overwrites them.
// So every class in a `*.svelte.ts` under `src/lib` with a `reset()` method
// registers it in its constructor, or is listed below with why not. A `reset`
// that takes an argument empties one thing on request and is not this.
import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import ts from 'typescript'
import { makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const lib = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'lib')

/** Classes whose `reset()` is not the lock's business. */
const EXCEPT = {
  'phone/phonebar.svelte.ts PhoneBar':
    'puts the default apps back on the bar: a choice kept on this device, not in the vault',
  'shell/glance.svelte.ts Glances':
    'the menu row that goes back to the usual counts: a choice kept on this device',
  'feed/reading.svelte.ts Reading': 'puts the default reading settings back: kept on this device',
  'money/moneyhome.svelte.ts SharedReads':
    'not a store: each store holding one resets it from its own onLock',
  'store/card-read.svelte.ts CardRead':
    'not a store: each store holding one resets it from its own onLock',
  'admin/admin.svelte.ts AdminState':
    'holds what the server told its administrator, not the vault; emptied when the connection changes',
  'settings/transfer.svelte.ts Transfer':
    'the cancel of an export or import, which gives up the transfer it holds',
}

const found = []
const unregistered = []
for (const file of readdirSync(lib, { recursive: true })) {
  const name = file.replaceAll('\\', '/')
  if (!name.endsWith('.svelte.ts')) continue
  const source = ts.createSourceFile(
    name,
    readFileSync(join(lib, file), 'utf8'),
    ts.ScriptTarget.Latest,
    true,
  )
  const visit = (node) => {
    if (ts.isClassDeclaration(node) && node.name) {
      const has = node.members.some(
        (m) =>
          ts.isMethodDeclaration(m) && m.name.getText() === 'reset' && m.parameters.length === 0,
      )
      if (has) {
        const key = `${name} ${node.name.text}`
        const constructed =
          node.members.find((m) => ts.isConstructorDeclaration(m))?.getText() ?? ''
        found.push(key)
        if (!/app\.onLock\(\(\) => this\.reset\(\)\)/.test(constructed)) unregistered.push(key)
      }
    }
    ts.forEachChild(node, visit)
  }
  visit(source)
}

check(
  'every store with a reset() registers it with app.onLock',
  unregistered.filter((key) => !(key in EXCEPT)),
  [],
)
check(
  'and EXCEPT lists only classes that have one and do not',
  Object.keys(EXCEPT).filter((key) => !unregistered.includes(key)),
  [],
)
check('the scan found the stores', found.length > 30, true)

finish('lock-reset')
