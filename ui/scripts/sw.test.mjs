// `public/sw.js`, the web app's service worker: what a push says when there is
// little to say, and that the address it carries is opened as it came.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const handlers = {}
const shown = []
const opened = []
const self = {
  addEventListener: (name, handler) => {
    handlers[name] = handler
  },
  registration: {
    showNotification: async (title, options) => {
      shown.push({ title, ...options })
    },
  },
  clients: {
    matchAll: async () => [],
    openWindow: async (address) => {
      opened.push(address)
    },
  },
  location: { origin: 'https://jatayu.example' },
}
runInNewContext(readFileSync(new URL('../public/sw.js', import.meta.url), 'utf8'), { self, URL })

/** Send `name` to the worker and wait for what it asked to be waited for. */
async function fire(name, event) {
  let waited
  handlers[name]({ ...event, waitUntil: (promise) => (waited = promise) })
  await waited
}

const push = (payload) => fire('push', { data: payload && { json: () => payload } })

await fire('push', {
  data: {
    json: () => {
      throw new Error('not JSON')
    },
  },
})
await push(null)
for (const unread of shown.splice(0)) {
  assert.equal(unread.title, 'Jatayu')
  assert.equal(unread.body, 'Open Jatayu to see what this is.')
}

await push({ kind: 'notice', title: 'Dr. Rao' })
await push({ kind: 'notice', title: 'Dr. Rao', body: '  ' })
for (const bare of shown.splice(0)) assert.equal(bare.body, 'Open Jatayu to read this.')

const url = '/?settings=mail&from=n_1'
await push({ kind: 'notice', title: 'Dr. Rao', body: 'Your results are in.', url })
const [whole] = shown.splice(0)
assert.equal(whole.body, 'Your results are in.')
await fire('notificationclick', {
  action: '',
  notification: { data: whole.data, close: () => {} },
})
assert.deepEqual(opened, [url], '`from` reaches the page untouched')

console.log('sw: all checks passed')
