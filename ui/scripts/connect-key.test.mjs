// `lib/models/connect.ts`: an OpenRouter key is checked before it is kept, so a
// mistyped one never takes the place of one that works.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  location: new URL('http://localhost/?unlocked=1'),
})

const {
  modules: [{ connectRouterKey, connectKey }, { models }, { api }],
  close,
} = await load(
  ['/src/lib/models/connect.ts', '/src/lib/models/models.svelte.ts', '/src/lib/api.ts'],
  { svelte: true },
)

const kept = []
let saved = 0
models.setKey = async (slot, key) => void kept.push([slot, key])
models.save = async () => void saved++
api.listModels = async () => []

const asked = []
let answer = async () => ({})
api.openrouterAccount = async (key) => {
  asked.push(key)
  return answer()
}

// Refused: said, and nothing here changed, with a model at OpenRouter or none.
answer = async () => {
  throw Object.assign(new Error('no such key'), { code: 'forbidden' })
}
const at = 'https://openrouter.ai/api/v1'
const none = await api.modelSettings()
for (const settings of [none, { ...none, large: { ...none.large, endpoint: at } }]) {
  api.modelSettings = async () => settings
  await models.refresh()
  await assert.rejects(connectRouterKey('sk-or-typo'), /didn’t accept that key/)
}
await assert.rejects(connectKey('openrouter', 'sk-or-typo'), /didn’t accept that key/)
assert.deepEqual([kept, saved], [[], 0])
assert.deepEqual(asked, ['sk-or-typo', 'sk-or-typo', 'sk-or-typo'], 'the typed key, not the kept')

// Taken, or OpenRouter could not say: kept.
for (const good of [
  async () => ({}),
  async () => {
    throw new Error('it is down')
  },
]) {
  answer = good
  kept.length = 0
  await connectRouterKey('sk-or-good')
  assert.ok(kept.length > 0 && kept.every(([, key]) => key === 'sk-or-good'))
}

await close()
console.log('connect-key ok')
