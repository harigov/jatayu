// `lib/platform.ts`: which device this is, from what it calls itself. Two of
// them lie: an iPad says it is a Mac, and an iPhone says it is "like" one.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/platform.ts')
const { canDial, deviceLabel, isIOS } = module

const IPHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1'
const ANDROID =
  'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36'
const MAC_EDGE =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0'
const LINUX_FIREFOX = 'Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0'
const MAC_SAFARI =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15'

/** Be this device for as long as `ask` takes. */
function on(userAgent, maxTouchPoints, ask) {
  const was = Object.getOwnPropertyDescriptor(globalThis, 'navigator')
  Object.defineProperty(globalThis, 'navigator', {
    value: { userAgent, maxTouchPoints },
    configurable: true,
  })
  try {
    return ask()
  } finally {
    Object.defineProperty(globalThis, 'navigator', was)
  }
}

try {
  assert.equal(deviceLabel(IPHONE), 'iPhone · Safari')
  assert.equal(deviceLabel(ANDROID), 'Android · Chrome')
  assert.equal(deviceLabel(MAC_EDGE), 'Mac · Edge')
  assert.equal(deviceLabel(LINUX_FIREFOX), 'Linux · Firefox')
  assert.equal(deviceLabel('something else'), 'Browser')

  assert.equal(on(IPHONE, 5, isIOS), true)
  assert.equal(on(MAC_SAFARI, 5, isIOS), true, 'an iPad, which says it is a Mac')
  assert.equal(on(MAC_SAFARI, 0, isIOS), false)
  assert.equal(on(ANDROID, 5, isIOS), false)
  assert.equal(on(LINUX_FIREFOX, 10, isIOS), false, 'a laptop with a touch screen')
  assert.equal(on(IPHONE, 5, canDial), true)
  assert.equal(on(ANDROID, 5, canDial), true)
  assert.equal(on(MAC_SAFARI, 0, canDial), true)
  assert.equal(on(LINUX_FIREFOX, 0, canDial), false)
  console.log('platform: all checks passed')
} finally {
  await close()
}
