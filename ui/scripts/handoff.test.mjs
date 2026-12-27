// How a page gives a file (`lib/files/handoff.ts`): the words on a phone and
// elsewhere, and whether the shell is asked or the webview downloads. Which of
// those a page is in is settled as its modules load, so each is loaded afresh.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const set = (key, value) =>
  Object.defineProperty(globalThis, key, { value, configurable: true, writable: true })

/** What was clicked to download. */
const downloads = []
/** What the shell was asked. */
const asked = []

set('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} })
set('document', {
  querySelector: () => null,
  documentElement: { style: { setProperty: () => {} }, classList: { toggle: () => {} } },
  addEventListener: () => {},
  createElement: () => ({
    click() {
      downloads.push(this.download)
    },
  }),
})
set('matchMedia', () => ({
  matches: false,
  addEventListener: () => {},
  removeEventListener: () => {},
}))

async function at({ search = '', agent = 'node', shell = false }) {
  set('navigator', { userAgent: agent, language: 'en-GB' })
  set('location', new URL(`http://localhost/${search}`))
  set('window', {
    addEventListener: () => {},
    removeEventListener: () => {},
    ...(shell && {
      __TAURI_INTERNALS__: {
        invoke: async (cmd, args) => {
          asked.push([cmd, args])
          return false
        },
        transformCallback: () => 1,
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      },
    }),
  })
  const { module, close } = await load('/src/lib/files/handoff.ts', { svelte: true })
  await close()
  return module
}

const desk = await at({})
assert.deepEqual([desk.sharesFiles, desk.giveWord, desk.saveWord], [false, 'Export', 'Save'])

const phone = await at({ search: '?mobile' })
assert.deepEqual([phone.sharesFiles, phone.giveWord, phone.saveWord], [true, 'Share', 'Share'])

// A browser downloads.
const later = globalThis.setTimeout
globalThis.setTimeout = (run, ms) => (ms === 60_000 ? 0 : later(run, ms))
assert.equal(await desk.giveText('subscriptions.opml', '<opml/>', 'text/x-opml'), true)
globalThis.setTimeout = later
assert.deepEqual(downloads, ['subscriptions.opml'])
assert.deepEqual(asked, [])

// A shell is asked, and its answer is passed on.
const shell = await at({ agent: 'Android', shell: true })
asked.length = 0
assert.equal(shell.sharesFiles, true)
assert.equal(await shell.giveText('a.txt', 'words', 'text/plain'), false)
assert.equal(await shell.giveBlob('abc', 'a.bin'), false)
assert.deepEqual(asked, [
  ['save_text', { name: 'a.txt', text: 'words' }],
  ['save_blob', { blob: 'abc', name: 'a.bin' }],
])
assert.deepEqual(downloads, ['subscriptions.opml'], 'and nothing is downloaded')

console.log('ok: a page gives a file the way its device does')
