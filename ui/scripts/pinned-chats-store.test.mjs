// Behaviour checks for the pinned chats in `agent.svelte.ts`: which chat is on
// screen when something is asked from elsewhere in the app, and what pinning
// does to the list.
//
// Driven through the real mock backend, as `assistant-store.test.mjs` is,
// since the order and the filtering of the list are the backend's as much as
// the store's.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [agentModule, stateModule, apiModule],
  close,
} = await load(
  ['/src/lib/assistant/agent.svelte.ts', '/src/lib/state.svelte.ts', '/src/lib/api.ts'],
  { svelte: true },
)
const { agent } = agentModule
const { app } = stateModule
const { api } = apiModule

const ids = (list) => list.map((t) => t.id)

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')

// ── loading ──────────────────────────────────────────────────────────
await agent.load()
assert.deepEqual(ids(agent.pinned), ['c-pin-fitness', 'c-pin-health'])
assert.equal(agent.own.id, 'c-own-week')
const everyday = agent.conversationId
assert.ok(agent.onRegular, 'an everyday chat is opened')
const fitness = agent.pinned[0]
const opened = agent.current
assert.ok(fitness.updatedAt > opened.updatedAt, 'though the pinned one is newer')
assert.ok(agent.ownFresh, 'what Jatayu wrote has not been on screen')

// The pinned ones come whatever the limit, and only they are left out when
// everyday chats alone are asked for.
const short = await api.conversations(1)
assert.deepEqual(ids(short).slice(1).sort(), ['c-pin-fitness', 'c-pin-health'])
assert.equal(short.length, 3)
assert.ok(!short[0].pin)

// ── openRegular ──────────────────────────────────────────────────────
assert.equal(await agent.openRegular(), true)
assert.equal(agent.conversationId, everyday, 'stays on an everyday one')

await agent.openThread('c-pin-fitness')
assert.equal(agent.onRegular, false)
agent.busy = true
assert.equal(await agent.openRegular(), false, 'a reply is being written there')
assert.equal(agent.conversationId, 'c-pin-fitness')
agent.busy = false
assert.equal(await agent.openRegular(), true)
assert.equal(agent.conversationId, everyday, 'leaves the pinned one')

await agent.startThread()
const unsaved = agent.conversationId
assert.notEqual(unsaved, everyday)
assert.equal(await agent.openRegular(), true)
assert.equal(agent.conversationId, unsaved, 'stays on a new one not yet saved')

// ── pinning ──────────────────────────────────────────────────────────
assert.equal(agent.current, null, 'nothing said in it, so not listed')
await assert.rejects(agent.pinThread(unsaved, ' ', '📚'), /needs a name/)
await assert.rejects(agent.pinThread(unsaved, 'Reading', ' '), /needs an emoji/)
await agent.pinThread(unsaved, '  Reading   list ', '📚')
assert.equal(agent.current.title, 'Reading list')
assert.deepEqual(ids(agent.pinned), ['c-pin-fitness', 'c-pin-health', unsaved])

const at = agent.pinned[0].pin.at
await agent.pinThread('c-pin-fitness', 'Running', '🏃')
assert.deepEqual(ids(agent.pinned), ['c-pin-fitness', 'c-pin-health', unsaved], 'keeps its place')
assert.equal(agent.pinned[0].pin.at, at)
assert.equal(agent.pinned[0].pin.emoji, '🏃')

await agent.unpinThread('c-pin-health')
assert.deepEqual(ids(agent.pinned), ['c-pin-fitness', unsaved])
const health = agent.threads.find((t) => t.id === 'c-pin-health')
assert.ok(health && !health.pin, 'back among the others, with what was said in it')
assert.equal(health.messages, 2)

// ── Jatayu's own ─────────────────────────────────────────────────────
agent.sawOwn()
assert.ok(agent.ownFresh, 'another chat being drawn is not this one seen')
await agent.openThread('c-own-week')
assert.ok(agent.ownFresh, 'open behind a list or a closed panel, it is not seen')
agent.sawOwn()
assert.equal(agent.ownFresh, false, 'seen once it is drawn')
await agent.openRegular()
assert.equal(agent.ownFresh, false, 'and stays seen after leaving it')

// ── two asked for, one after the other ───────────────────────────────
{
  const slow = agent.openThread('c-pin-fitness')
  await agent.startThread()
  await slow
  assert.equal(agent.current, null, 'New chat was pressed last')
  assert.equal(agent.turns.length, 0)
}

// ── leaving the Assistant's page ─────────────────────────────────────
await agent.openThread('c-pin-fitness')
agent.leave()
await agent.openRegular()
assert.ok(agent.onRegular, 'the side panel gets an everyday chat')

await agent.openThread('c-pin-fitness')
agent.busy = true
agent.leave()
assert.equal(agent.conversationId, 'c-pin-fitness', 'not while a reply is being written')
assert.equal(agent.left, true, 'but once it is over')
agent.busy = false
assert.equal(await agent.openRegular(), true)
assert.equal(agent.left, false)

{
  const reading = agent.openThread('c-pin-fitness')
  agent.leave()
  await reading
  assert.ok(agent.onRegular, 'one still being read does not follow to the side panel')
}

await close()
console.log('pinned-chats-store: all checks passed')

// Unlocking arms the app's idle-vault poll; see `jobs-store.test.mjs`.
process.exit(0)
