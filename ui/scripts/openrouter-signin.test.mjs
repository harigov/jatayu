// `lib/models/openrouter.ts`: reading a pasted code, and that choosing another
// way to connect stops the wait first, so nothing finishes twice.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ window: true, localStorage: true, matchMedia: true, document: true, location: true })

const { module, close } = await load('/src/lib/models/openrouter.ts', { svelte: true })
const { pastedCode, connectOpenRouter, stopOpenRouterSignIn } = module

assert.equal(pastedCode('  abc123 \n'), 'abc123')
assert.equal(pastedCode('https://openrouter.ai/auth?code=abc123'), 'abc123')
assert.equal(pastedCode('http://localhost:1/cb?state=s&code=a%2Fb#top'), 'a/b')
assert.equal(pastedCode('code=abc123'), 'abc123')
assert.equal(pastedCode('abc='), 'abc=')

/** Steps that write down what was asked, in order. */
function steps(over = {}) {
  const log = []
  let refuse
  const all = {
    catchBegin: async () => ({ catchId: 'c1', redirect: 'http://127.0.0.1:1/callback' }),
    begin: async () => ({ url: 'https://openrouter.ai/auth?state=s' }),
    open: async () => true,
    wait: () =>
      new Promise((_, reject) => {
        log.push('wait')
        refuse = reject
      }),
    cancel: async () => {
      log.push('cancel')
      refuse?.(Object.assign(new Error('canceled'), { code: 'cancelled' }))
    },
    finish: async () => {
      log.push('finish')
      return { filled: [] }
    },
    ...over,
  }
  return { log, all }
}

const tick = () => new Promise((r) => setTimeout(r, 0))

// Choosing another way cancels the wait, and the old attempt says nothing.
{
  const { log, all } = steps()
  const signing = connectOpenRouter(all).catch((e) => e.message)
  await tick()
  assert.equal(await stopOpenRouterSignIn(), true)
  log.push('fallback')
  assert.equal(await signing, '')
  assert.deepEqual([log[0], log[1], log.at(-1)], ['wait', 'cancel', 'fallback'])
  assert.ok(!log.includes('finish'))
}

// Stopped before the shell had even bound: that catch is cancelled when it comes.
{
  const { log, all } = steps()
  const signing = connectOpenRouter(all).catch((e) => e.message)
  assert.equal(await stopOpenRouterSignIn(), true)
  assert.equal(await signing, '')
  assert.deepEqual(log, ['cancel'])
}

// A code that is already being traded cannot be taken back.
{
  const { all } = steps({ wait: async () => ({ state: 's', code: 'c' }) })
  const signing = connectOpenRouter(all)
  await tick()
  assert.equal(await stopOpenRouterSignIn(), false)
  await signing
}

// A sheet the person closed says so.
{
  const { all } = steps({
    wait: async () => {
      throw Object.assign(new Error('The sign-in was canceled'), { code: 'cancelled' })
    },
  })
  await assert.rejects(connectOpenRouter(all), /closed before it finished/)
}

await close()
console.log('openrouter-signin ok')
