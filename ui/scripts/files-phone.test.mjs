// Files on a phone that holds its own vault: the vault is "local" to it, yet
// it has no system picker and no other program to open a file in, so adding
// goes through the page's own input. `files-store.test.mjs` is the computer's
// half of this.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

/** The inputs the page made and pressed. */
const pressed = []

stubBrowser({
  // A phone's page also listens for its window changing size.
  window: Object.assign(globalThis, { addEventListener: () => {} }),
  localStorage: true,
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
    createElement: () => ({
      click() {
        pressed.push(this.type)
      },
    }),
  },
  location: new URL('http://localhost/?mobile&unlocked=1'),
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const { module, close } = await load('/src/lib/files/files.svelte.ts', { svelte: true })
const { files } = module

Object.defineProperty(files, 'supported', { value: true })
files.status = { supported: true, local: true, state: { state: 'available' } }

assert.equal(files.local, false, 'no system picker for folders')
assert.equal(files.canPickNatively, false, 'nor for files')

files.create()
assert.deepEqual(pressed, ['file'], 'adding opens the page’s own input')

await close()
console.log('ok: a phone with its own vault picks files through the page')
