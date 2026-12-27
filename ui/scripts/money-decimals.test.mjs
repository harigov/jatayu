// Stored amounts are whole minor units, read back by a table of decimal places
// that the vault and the interface each keep. The two say the same of every
// code: `money::amount::minor_exponent` and `minorExponent`.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load } from './harness.mjs'

const rust = readFileSync(
  new URL('../../crates/jatayu-core/src/money/amount.rs', import.meta.url),
  'utf8',
)
const start = rust.indexOf('pub fn minor_exponent')
const table = rust.slice(start, rust.indexOf('_ => 2,', start))
assert.ok(start >= 0 && table.length > 0, 'the vault’s table is where it was')

/** Each code the vault gives other than two places, with how many. */
const theirs = new Map()
for (const arm of table.matchAll(/((?:\|?\s*"[A-Z]{3}"\s*)+)=>\s*(\d)/g)) {
  for (const code of arm[1].matchAll(/"([A-Z]{3})"/g)) theirs.set(code[1], Number(arm[2]))
}
assert.equal(theirs.size, 24, 'seventeen with none and seven with three')

const { module: money, close } = await load('/src/lib/money/money.ts')
const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
const differ = []
for (const a of letters) {
  for (const b of letters) {
    for (const c of letters) {
      const code = a + b + c
      if (money.minorExponent(code) !== (theirs.get(code) ?? 2)) differ.push(code)
    }
  }
}
assert.deepEqual(differ, [], 'codes the two tables disagree about')

await close()
