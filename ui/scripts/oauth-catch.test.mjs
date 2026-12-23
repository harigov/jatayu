// `lib/accounts/oauth-catch.ts`: reading the address a browser landed on. It is
// pasted by a person, so what matters is what it refuses.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/accounts/oauth-catch.ts')
const { parsePastedAddress } = module

assert.deepEqual(parsePastedAddress('http://127.0.0.1:41234/callback?code=4%2Fabc&state=xyz'), {
  code: '4/abc',
  state: 'xyz',
})
assert.deepEqual(parsePastedAddress('  http://localhost:1/cb?state=s&code=c&scope=a+b \n'), {
  code: 'c',
  state: 's',
})
assert.deepEqual(parsePastedAddress('http://[::1]:9/cb?code=c&state=s#frag'), {
  code: 'c',
  state: 's',
})
assert.deepEqual(parsePastedAddress('?code=c&state=s'), { code: 'c', state: 's' })

const denied = parsePastedAddress(
  'http://127.0.0.1:1/cb?error=access_denied&error_description=User+said+no&state=s',
)
assert.ok('error' in denied && denied.error.includes('User said no'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?error=access_denied'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?code=c'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?state=s'))
assert.ok('error' in parsePastedAddress('   '))
assert.ok('error' in parsePastedAddress('hello there'))

await close()
console.log('oauth-catch ok')
