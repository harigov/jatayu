// What somebody agrees to before their mail is read -- see
// `src/lib/models/consent.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: consent, close } = await load('/src/lib/models/consent.ts')
const { consentCovers, consentSentTo, consentStaysHere } = consent

const OPENAI = 'https://api.openai.com/v1'
const OLLAMA = 'http://localhost:11434/v1'
const mine = `server:${OPENAI}`

// ── covering ─────────────────────────────────────────────────────────

assert.ok(consentCovers(OPENAI, OPENAI))
assert.ok(consentCovers(`${OLLAMA}, ${mine}`, mine))
assert.ok(!consentCovers(OPENAI, mine), 'the same address as my own is another agreement')
assert.ok(!consentCovers(mine, `${OLLAMA}, ${mine}`))
assert.ok(!consentCovers(null, OPENAI))
assert.ok(!consentCovers(OPENAI, null))

// ── the sentence ─────────────────────────────────────────────────────

const tier = (baseUrl) => ({ baseUrl, model: 'm' })
const settings = { large: null, medium: tier(null), small: null, decision: null }

assert.equal(consentSentTo(OPENAI, settings), 'OpenAI')
assert.equal(consentSentTo(mine, settings), 'your server’s AI, at api.openai.com')
assert.equal(
  consentSentTo(`${OLLAMA}, ${mine}`, settings),
  'Ollama and your server’s AI, at api.openai.com',
)
assert.equal(consentSentTo(`server:${OLLAMA}`, settings), 'your server’s AI, on the server itself')

const local = { large: null, medium: tier(OLLAMA), small: null, decision: null }
assert.ok(consentStaysHere(OLLAMA, local))
assert.ok(!consentStaysHere(`server:${OLLAMA}`, local), 'a server is another computer')

await close()
console.log('consent: all checks passed')
