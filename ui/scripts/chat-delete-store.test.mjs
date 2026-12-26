// Behaviour checks for deleting chats in `agent.svelte.ts`: one or many, what
// "All" picks, what happens to the chat on screen, and the Undo.
//
// Driven through the real mock backend, as `pinned-chats-store.test.mjs` is:
// what comes back from Recently deleted is the backend's to say.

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
  modules: [agentModule, rulesModule, stateModule, apiModule, notifyModule, typesModule],
  close,
} = await load(
  [
    '/src/lib/assistant/agent.svelte.ts',
    '/src/lib/assistant/agent.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/types.ts',
  ],
  { svelte: true },
)
const { agent } = agentModule
const { deleteQuestion, pickedByAll, rowsBetween } = rulesModule
const { app } = stateModule
const { api } = apiModule
const { notify } = notifyModule
const { VaultError } = typesModule

const ids = (list) => list.map((t) => t.id)
const said = () => notify.toasts.at(-1)
/** Long enough for a chat that should not open to have opened. */
const quiet = () => new Promise((done) => setTimeout(done, 150))
/** Wait for something to be so. The mock answers each call after a moment. */
async function until(so, what) {
  for (let i = 0; i < 100; i++) {
    if (so()) return
    await new Promise((done) => setTimeout(done, 20))
  }
  assert.fail(`never happened: ${what}`)
}
/** Press the Undo on the last toast, and wait until `back` are listed again
 *  and the list has been read for the last time. */
async function undo(...back) {
  const toast = said()
  assert.equal(toast.action.label, 'Undo')
  const read = api.conversations
  let reads = 0
  api.conversations = (...args) => read(...args).finally(() => reads++)
  notify.act(toast)
  await until(() => reads > 0, 'the list read again')
  api.conversations = read
  for (const id of back) assert.ok(ids(agent.threads).includes(id), `${id} is back`)
}

// ── the rules ────────────────────────────────────────────────────────
{
  const chat = (id, more = {}) => ({ id, title: id, updatedAt: '2026-12-26T09:00:00Z', ...more })
  const now = new Date('2026-12-26T12:00:00Z')
  const pin = (at) => ({ pin: { emoji: '🏃', at } })
  const list = [
    chat('a'),
    chat('wing', { fromAssistant: true }),
    chat('old-wing', { fromAssistant: true, updatedAt: '2026-12-01T09:00:00Z' }),
    chat('p', pin('2026-12-01T09:00:00Z')),
  ]
  assert.deepEqual(pickedByAll(list, now), ['a', 'old-wing'], 'what is above the dates stays')

  const order = ['a', 'b', 'c', 'd']
  assert.deepEqual(rowsBetween(order, 'b', 'd'), ['b', 'c', 'd'])
  assert.deepEqual(rowsBetween(order, 'd', 'b'), ['b', 'c', 'd'], 'upwards is the same rows')
  assert.deepEqual(rowsBetween(order, null, 'c'), ['c'])
  assert.deepEqual(rowsBetween(order, 'gone', 'c'), ['c'])

  assert.equal(deleteQuestion([]), null)
  assert.equal(deleteQuestion([list[0], list[1]]), null, 'an everyday chat is not asked about')
  assert.equal(deleteQuestion([list[3]]).title, 'Delete this chat?')
  assert.match(deleteQuestion([list[3]]).detail, /^“p” is pinned\. It waits in Recently deleted/)
  const both = deleteQuestion([...list, chat('q', pin('2026-12-02T09:00:00Z'))])
  assert.equal(both.title, 'Delete 5 chats?')
  assert.match(both.detail, /^2 are pinned\. They wait/)
}

await app.start()
await agent.load()
const all = ids(agent.threads)
const everyday = ids(agent.threads.filter((t) => !t.pin && t.id !== agent.own.id))
assert.ok(everyday.length >= 3, 'the mock vault has chats enough to delete')

// ── one, not the one on screen ───────────────────────────────────────
{
  const [open, other] = everyday
  assert.equal(agent.conversationId, open)
  const before = await api.conversationMessages(other)
  await agent.deleteThreads([other], { replaced: () => assert.fail('the open chat stays') })
  assert.equal(agent.conversationId, open)
  assert.ok(!ids(agent.threads).includes(other))
  assert.equal(said().title, 'Chat deleted')
  assert.ok(
    (await api.listTrash()).some((t) => t.recordId === other),
    'in Recently deleted',
  )

  await undo(other)
  assert.deepEqual(ids(agent.threads).sort(), [...all].sort())
  assert.deepEqual(await api.conversationMessages(other), before, 'with what was said in it')
  assert.equal(agent.conversationId, open)
}

// ── the one on screen ────────────────────────────────────────────────
{
  const [open] = everyday
  const caret = agent.focusTick
  let listedThen = null
  await agent.deleteThreads([open], { replaced: () => (listedThen = ids(agent.threads)) })
  assert.ok(listedThen.includes(open), 'the new chat is there before the old one goes')
  assert.notEqual(agent.conversationId, open)
  assert.deepEqual(agent.turns, [], 'a new chat is on screen')
  assert.equal(agent.focusTick, caret, 'and the caret stays put, so Z is Undo and not a letter')
  await undo(open)
  await until(() => agent.conversationId === open, 'Undo opens it again')
  assert.ok(agent.turns.length > 0)

  // Not once another chat has been gone on with.
  await agent.deleteThreads([open])
  await agent.openThread('c-pin-fitness')
  await undo(open)
  await quiet()
  assert.equal(agent.conversationId, 'c-pin-fitness')
  // Nor on a phone that shows the list it was deleted from.
  await agent.openThread(open)
  await agent.deleteThreads([open], { reopen: false })
  await undo(open)
  await quiet()
  assert.notEqual(agent.conversationId, open, 'though it is back')
  await agent.openThread(open)
}

// ── one being answered, or talked in ─────────────────────────────────
for (const doing of ['busy', 'talking']) {
  const [open, other] = everyday
  agent[doing] = true
  assert.equal(agent.canDelete(open), false)
  assert.equal(agent.canDelete(other), true)
  await agent.deleteThreads([open])
  assert.ok(ids(agent.threads).includes(open), `not deleted while ${doing}`)
  agent.startSelecting(open)
  assert.deepEqual(agent.checked, [])
  agent.checkAll()
  assert.ok(!agent.isChecked(open), 'nor picked by All')
  agent.stopSelecting()
  agent[doing] = false
}

// ── picking many ─────────────────────────────────────────────────────
{
  agent.startSelecting(everyday[0])
  assert.equal(agent.selecting, true)
  assert.deepEqual(ids(agent.checked), [everyday[0]], 'with the one it was asked for')
  agent.toggleChecked(everyday[2], everyday)
  assert.deepEqual(ids(agent.checked), everyday.slice(0, 3), 'Shift picks the rows between')
  agent.toggleChecked(everyday[1])
  assert.deepEqual(ids(agent.checked), [everyday[0], everyday[2]])

  agent.clearChecked()
  assert.equal(agent.selecting, true, 'clearing is not stopping')
  agent.toggleChecked('c-pin-health')
  agent.checkAll()
  assert.deepEqual(
    ids(agent.checked).sort(),
    [...everyday, 'c-pin-health'].sort(),
    'All adds to what was picked above the dates, and leaves the rest of it',
  )

  // One gone from elsewhere is not picked any more.
  await api.deleteConversation(everyday[1])
  await agent.refreshThreads()
  assert.ok(!ids(agent.checked).includes(everyday[1]))

  const doomed = ids(agent.checked)
  await agent.deleteThreads(doomed)
  assert.equal(agent.selecting, false, 'picking ends with what was done')
  assert.equal(said().title, `${doomed.length} chats deleted`)
  assert.deepEqual(ids(agent.threads).sort(), ['c-own-week', 'c-pin-fitness'])

  await undo(...doomed)
  assert.deepEqual(
    ids(agent.threads).sort(),
    all.filter((id) => id !== everyday[1]).sort(),
    'all of them back at once, and not the one deleted elsewhere',
  )
  assert.equal(agent.pinned.length, 2, 'the pinned one still pinned')
}

// ── a server from before it, and one that cannot ─────────────────────
{
  const many = api.deleteConversations
  const [open, other] = everyday
  api.deleteConversations = () => Promise.reject(new VaultError('unknown_command', 'no such'))
  await agent.deleteThreads([open, other].filter((id) => ids(agent.threads).includes(id)))
  assert.ok(!ids(agent.threads).includes(open), 'one at a time, then')
  await undo(open)

  // The connection goes after the first: that one is told of, and comes back.
  const one = api.deleteConversation
  const [goes, stays] = ids(agent.threads)
  let tried = 0
  api.deleteConversation = (id) =>
    ++tried === 1 ? one(id) : Promise.reject(new VaultError('unreachable', 'no answer'))
  await agent.deleteThreads([goes, stays, ids(agent.threads)[2]])
  assert.equal(tried, 2, 'and the rest are not tried in turn')
  assert.equal(said().title, 'Chat deleted')
  assert.match(said().body, /^2 chats couldn’t be deleted\./)
  assert.ok(ids(agent.threads).includes(stays))
  api.deleteConversation = one
  await undo(goes)

  const two = ids(agent.threads).slice(0, 2)
  api.deleteConversations = async (asked) => many(asked.slice(0, 1))
  await agent.deleteThreads(two)
  assert.equal(said().title, 'Chat deleted')
  assert.match(said().body, /^1 chat couldn’t be deleted\. Jatayu may be replying/)
  assert.ok(ids(agent.threads).includes(two[1]), 'and it is listed again')
  await undo(two[0])

  const toasts = notify.toasts.length
  const listed = ids(agent.threads)
  api.deleteConversations = () => Promise.reject(new VaultError('storage', 'the disk is full'))
  await agent.deleteThreads([listed[1]])
  assert.deepEqual(ids(agent.threads), listed, 'nothing went')
  assert.ok(notify.toasts.slice(toasts).every((t) => t.action?.label !== 'Undo'))

  // Nor is the one on screen left, when it is in use from somewhere else.
  await agent.openThread(open)
  api.deleteConversations = () => Promise.reject(new VaultError('busy', 'still replying'))
  await agent.deleteThreads([open])
  assert.equal(agent.conversationId, open, 'back to it')
  assert.ok(ids(agent.threads).includes(open))
  api.deleteConversations = many
}

// ── locked ───────────────────────────────────────────────────────────
{
  const [first] = ids(agent.threads)
  await agent.deleteThreads([first])
  const toast = said()
  agent.startSelecting()
  agent.reset()
  assert.equal(agent.selecting, false)
  notify.act(toast)
  await quiet()
  assert.ok(
    (await api.listTrash()).some((t) => t.recordId === first),
    'an Undo from before the lock does nothing after it',
  )
}

await close()
console.log('chat-delete-store: all checks passed')

// Unlocking arms the app's idle-vault poll; see `jobs-store.test.mjs`.
process.exit(0)
