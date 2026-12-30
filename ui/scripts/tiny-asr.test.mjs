// Behaviour checks for what Settings → Models offers from TinyASR's packs --
// see `src/lib/models/tiny-asr.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: t, close } = await load('/src/lib/models/tiny-asr.ts')

const pack = (id, languageCodes, over = {}) => ({ id, languageCodes, installed: false, ...over })
const western = pack('tinyAsr.en-es-it-pt', ['en', 'es', 'it', 'pt'])
const eastern = pack('tinyAsr.en-ru-uk', ['en', 'ru', 'uk'])
const south = pack('tinyAsr.ta-te-kn-ml', ['ta', 'te', 'kn', 'ml'])
const parakeet = { id: 'parakeetV3', installed: true }
const ids = (list) => list.map((m) => m.id)

// ── Downloaded at all ─────────────────────────────────────────────

assert.equal(t.isDownloaded([parakeet, south], 'parakeetV3'), true)
assert.equal(t.isDownloaded([parakeet, south], 'tinyAsr'), false)
assert.equal(t.isDownloaded([{ ...south, installed: true }], 'tinyAsr'), true)

// ── The language menu ─────────────────────────────────────────────

const menu = t.tinyLanguages([parakeet, western, eastern], null)
assert.deepEqual(menu[0], { value: '', label: 'Detect among your downloads' })
assert.deepEqual(
  menu.slice(1).map((o) => o.label),
  ['English', 'Italian', 'Portuguese', 'Russian', 'Spanish', 'Ukrainian'],
)
// One written more than one way is offered in each, and never as a bare code.
const written = pack('tinyAsr.zh-no-ku', [
  'zh-Hans',
  'zh-Hant',
  'no-Bokmål',
  'no-Nynorsk',
  'ku-Sorani',
])
assert.deepEqual(
  t
    .tinyLanguages([written], 'nn')
    .slice(1)
    .map((o) => `${o.value}: ${o.label}`),
  [
    'ckb: Central Kurdish',
    'zh-Hans: Chinese (Simplified)',
    'zh-Hant: Chinese (Traditional)',
    'kmr: Kurdish',
    'nb: Norwegian Bokmål',
    'nn: Norwegian Nynorsk',
  ],
)
assert.equal(t.hears(written, 'nb-NO'), true)
assert.equal(t.tinyLanguages([western], 'en-GB').at(-1).value, 'en-GB')
assert.equal(t.tinyLanguages([western], 'not a code').at(-1).label, 'not a code')

// ── The downloads ─────────────────────────────────────────────────

const all = [parakeet, western, eastern, south]
assert.deepEqual(ids(t.packsToShow(all, 'te')), ['tinyAsr.ta-te-kn-ml'])
// English is fetched from the first pack that has it…
assert.deepEqual(ids(t.packsToShow(all, 'en-GB')), ['tinyAsr.en-es-it-pt'])
// …but heard with a downloaded one that has it.
const here = [western, { ...eastern, installed: true }, south]
assert.deepEqual(ids(t.packsToShow(here, 'en')), ['tinyAsr.en-ru-uk'])
// What is here stays listed under another language, to be deleted.
assert.deepEqual(ids(t.packsToShow(here, 'te')), ['tinyAsr.ta-te-kn-ml', 'tinyAsr.en-ru-uk'])
assert.deepEqual(ids(t.packsToShow(here, null)), ['tinyAsr.en-ru-uk'])
assert.deepEqual(ids(t.packsToShow(all, null)), [])

await close()
