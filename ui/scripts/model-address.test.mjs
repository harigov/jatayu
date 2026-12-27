// Which model addresses are on the home network -- see
// `src/lib/models/address.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: address, close } = await load('/src/lib/models/address.ts')
const { isHomeHttp, needsNoKey } = address

for (const url of [
  'http://10.0.0.7:11434/v1',
  'http://172.31.0.1',
  'http://192.168.1.5:11434',
  'http://100.100.20.3/v1',
  'http://[fd00::5]:11434',
  'http://[fe80::1]',
  'http://[::ffff:192.168.1.5]',
  'http://ollama:11434/v1',
  'http://nas.local/v1',
  'http://pi.home.arpa',
]) {
  assert.ok(isHomeHttp(url), url)
  assert.ok(needsNoKey(url), url)
}

for (const url of [
  'http://gateway.example.com/v1',
  'http://8.8.8.8',
  'http://172.32.0.1',
  'http://192.168.1.5.example.com',
  'http://[2001:db8::1]',
  'https://192.168.1.5',
  '',
  null,
]) {
  assert.ok(!isHomeHttp(url), String(url))
}

// This computer is not another one on the network, and needs no key either.
assert.ok(!isHomeHttp('http://localhost:11434/v1'))
assert.ok(needsNoKey('http://localhost:11434/v1'))
assert.ok(!needsNoKey('https://api.openai.com/v1'))

await close()
console.log('model address: all checks passed')
