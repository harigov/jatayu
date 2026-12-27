// `lib/phone/screen-awake.ts`: the screen is asked for, asked for again when
// the page comes back, and let go of once.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const locks = []
const listeners = new Set()
const define = (name, value) =>
  Object.defineProperty(globalThis, name, { value, configurable: true, writable: true })
define('document', {
  visibilityState: 'visible',
  addEventListener: (_, listener) => listeners.add(listener),
  removeEventListener: (_, listener) => listeners.delete(listener),
})
define('navigator', {
  wakeLock: {
    request: async () => {
      const lock = { released: 0, gone: null }
      lock.addEventListener = (_, listener) => (lock.gone = listener)
      lock.release = async () => void (lock.released += 1)
      locks.push(lock)
      return lock
    },
  },
})

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))
const comeBack = () => listeners.forEach((listener) => listener())

const { module, close } = await load('/src/lib/phone/screen-awake.ts')

const letGo = module.holdScreen()
await settle()
assert.equal(locks.length, 1, 'asked at once')

comeBack()
await settle()
assert.equal(locks.length, 1, 'still held: not asked twice')

// The browser lets go of it when the page is hidden.
globalThis.document.visibilityState = 'hidden'
locks[0].gone()
comeBack()
await settle()
assert.equal(locks.length, 1, 'not asked for a page nobody sees')

globalThis.document.visibilityState = 'visible'
comeBack()
await settle()
assert.equal(locks.length, 2, 'asked again on the way back')

letGo()
letGo()
assert.equal(locks[1].released, 1, 'let go of once')
assert.equal(listeners.size, 0, 'nothing left listening')

// Let go of before the browser answered.
const early = module.holdScreen()
early()
await settle()
assert.equal(locks[2].released, 1)

// A browser with no wake lock.
define('navigator', {})
module.holdScreen()()

await close()
console.log('screen-awake: all checks passed')
