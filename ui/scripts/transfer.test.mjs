// Taking data out and putting it back on a phone (`transfer.svelte.ts`): an
// archive is read a piece at a time, and what an export had to leave out is
// still said when the share sheet announces nothing.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: {
    addEventListener: () => {},
    removeEventListener: () => {},
    __TAURI_INTERNALS__: {
      invoke: async () => null,
      transformCallback: () => 1,
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
    },
  },
  localStorage: true,
  matchMedia: true,
  document: true,
  location: new URL('http://localhost/'),
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'Android', language: 'en-GB' },
  configurable: true,
})

const {
  modules: [transferModule, apiModule],
  close,
} = await load(['/src/lib/settings/transfer.svelte.ts', '/src/lib/api.ts'], { svelte: true })
const { transfer, picksByDialog } = transferModule
const { api } = apiModule

assert.equal(picksByDialog, false, 'a phone picks an archive with the page’s input')

// ── in ───────────────────────────────────────────────────────────────

const written = []
api.startImport = async () => ({ handle: 'in', chunk: 4 })
api.writeImport = async (_handle, offset, data) => void written.push([offset, atob(data)])
api.readImport = async () => ({ parts: [] })
api.endImport = async () => {}

const archive = new Blob(['abcdefghij'])
await transfer.offerFile({
  name: 'export.zip',
  size: archive.size,
  slice: (from, to) => archive.slice(from, to),
  arrayBuffer: () => assert.fail('the whole archive was read at once'),
})
assert.deepEqual(written, [
  [0, 'abcd'],
  [4, 'efgh'],
  [8, 'ij'],
])
assert.equal(transfer.incoming?.name, 'export.zip')

// ── out ──────────────────────────────────────────────────────────────

let leftOut = ['one']
api.startExport = async () => ({
  handle: 'out',
  name: 'jatayu.zip',
  bytes: 1,
  manifest: { leftOut },
})
api.saveExport = async () => false

await transfer.exportNow()
assert.equal(transfer.outcome, 'One item couldn’t be read and isn’t in it.')

leftOut = []
await transfer.exportNow()
assert.equal(transfer.outcome, null, 'with nothing missing, the share sheet says enough')

await close()
console.log('ok: a phone reads an archive in pieces and says what an export left out')
