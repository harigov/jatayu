// Taking back what was done to mail, against the mock: the ten seconds an
// Undo is offered for, archives, trashes and blocks undone, mail marked as
// spam and not, and a noisy sender making way for the next.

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
  modules: [
    { mail },
    { undo, UNDO_SECONDS },
    { mailHome },
    mailApi,
    { app },
    { NOISY_SHOWN },
    { api },
  ],
  close,
} = await load(
  [
    '/src/lib/mail/mail.svelte.ts',
    '/src/lib/ui/undo.svelte.ts',
    '/src/lib/mail/mailhome.svelte.ts',
    '/src/lib/mail/mail-api.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/mail/mailhome.ts',
    '/src/lib/api.ts',
  ],
  { svelte: true },
)

await app.start()
await mail.start()
await mail.selectMailbox('unified:inbox')

const listed = (id) => mail.threads.some((t) => t.id === id)

// ── the pill itself ──────────────────────────────────────────────────

{
  const took = []
  undo.offer('first', async () => took.push('first'))
  undo.offer('second', async () => took.push('second'))
  assert.equal(undo.latest.text, 'second', 'the newest is the one on screen')
  assert.equal(undo.secondsLeft, UNDO_SECONDS)
  assert.equal(UNDO_SECONDS, 10)
  await undo.take()
  assert.equal(undo.latest.text, 'first', 'and the one before waits behind it')
  await undo.take()
  assert.deepEqual(took, ['second', 'first'])
  await undo.take()
  assert.deepEqual(took, ['second', 'first'], 'nothing left is nothing done')
  assert.equal(undo.latest, null)

  // Each goes when its own ten seconds are up, by the clock.
  const real = Date.now
  undo.offer('late', async () => took.push('late'))
  Date.now = () => real() + (UNDO_SECONDS + 1) * 1000
  await new Promise((done) => setTimeout(done, 400))
  Date.now = real
  assert.equal(undo.latest, null, 'gone when its time is up')
}

// ── archives and trashes ─────────────────────────────────────────────

for (const [what, act, said] of [
  ['archive', (ids) => mail.archiveThreads(ids, 'from Ann'), 'Archived 2 conversations from Ann'],
  ['trash', (ids) => mail.trashThreads(ids), 'Moved 2 conversations to Trash'],
]) {
  const ids = mail.threads.slice(0, 2).map((t) => t.id)
  const undone = mail.undone
  assert.equal(await act(ids), true)
  assert.ok(!ids.some(listed), `${what}: gone from the list`)
  assert.equal(undo.latest.text, said)
  await undo.take()
  await mail.refresh()
  assert.ok(ids.every(listed), `${what}: back where they were`)
  assert.equal(mail.undone, undone + 1, `${what}: and a list elsewhere hears of it`)
}

// ── one conversation as spam, and not ────────────────────────────────

{
  const [id] = mail.threads.map((t) => t.id)
  await mail.spamMany([id])
  assert.ok(!listed(id))
  assert.match(undo.latest.text, /spam/i)
  await undo.take()
  await mail.refresh()
  assert.ok(listed(id), 'an Undo puts it back')

  await mail.spamMany([id])
  await mail.selectMailbox('unified:spam')
  await mail.refresh()
  assert.ok(listed(id), 'marked as spam, it is in Spam at once')
  await mail.notSpamMany([id])
  assert.ok(!listed(id))
  await mail.selectMailbox('unified:inbox')
  await mail.refresh()
  assert.ok(listed(id), 'and back in the Inbox once it is not')
}

// ── a sender blocked, all their mail with them ───────────────────────

for (const spam of [false, true]) {
  const senders = await mailApi.inboxSenders({ days: null, history: true })
  const bad = senders.find((s) => s.likelySpam && !s.blocked)
  assert.ok(bad, 'the seed has a likely spammer')
  assert.equal(bad.answered, false, 'who has never been written to')
  const refs = bad.accounts.map((account) => ({ account, email: bad.email }))
  const who = { addresses: [bad.email], domains: [], spam }
  assert.equal(await mail.blockSenders(who, refs, bad.name), true)
  assert.ok(
    undo.latest.text.startsWith(spam ? `Marked ${bad.name} as spam` : `Blocked ${bad.name}`),
  )
  const kept = async () =>
    (await mailApi.inboxSenders({ days: null })).some((s) => s.email === bad.email)
  const blocks = async () =>
    (await mailApi.screener()).blocked.filter((b) => b.value === bad.email.toLowerCase())
  assert.equal(await kept(), false, 'their mail left the Inbox')
  assert.deepEqual(
    (await blocks()).map((b) => b.spam),
    [spam],
  )
  await undo.take()
  assert.equal(await kept(), true, 'one Undo brings it back')
  assert.deepEqual(await blocks(), [], 'and unblocks them')
}

// ── a block over a block, and one that fails partway ─────────────────

{
  const blocked = async () => (await mailApi.screener()).blocked
  const [old] = await blocked()
  assert.ok(old?.kind === 'domain' && old.spam, 'the seed has a domain marked as spam')
  const who = { addresses: [], domains: [old.value] }
  assert.equal(await mail.blockSenders(who, [], old.value), true)
  assert.equal((await blocked())[0].spam, false)
  await undo.take()
  assert.deepEqual((await blocked())[0], old, 'the block from before stands again')

  // The second thousand is refused, for naming the person themselves: the
  // first stays blocked, and says so with an Undo of its own.
  const before = await blocked()
  const addresses = Array.from({ length: 1001 }, (_, i) => `n${i}@noise.example`)
  addresses.push('me@gmail.com')
  assert.equal(await mail.blockSenders({ addresses, domains: [] }, [], '1,002 senders'), false)
  assert.equal(undo.latest.text, 'Blocked 1,000 senders')
  assert.equal((await blocked()).length, before.length + 1000)
  await undo.take()
  assert.deepEqual(await blocked(), before)
}

// ── a whole conversation filed for one of the people in it ───────────

{
  const [noisy] = (await mailApi.mailHome(null)).noisy
  const { categories } = (await api.mailSorting()).sorting
  await mail.fileThreads(noisy.threads, categories[0].id, 'sender', [noisy.email])
  const detail = await mailApi.getThread(noisy.threads[0])
  const theirs = detail.messages.findLast((m) => m.from.email.toLowerCase() === noisy.email)
  assert.equal(theirs.category, categories[0].treatAs)
}

// ── the noisy senders ────────────────────────────────────────────────

{
  await mailHome.refresh({ quiet: true })
  const before = mailHome.noisy.map((s) => s.email)
  assert.ok(before.length > 1, 'the seed has noisy senders')
  assert.ok(before.length <= NOISY_SHOWN)

  // The row goes at the press, not when the work is done.
  let finish
  const [first] = mailHome.noisy
  const working = mailHome.dealWith(first, () => new Promise((done) => (finish = done)))
  assert.ok(!mailHome.noisy.some((s) => s.email === first.email), 'gone at once')
  while (!finish) await new Promise((done) => setTimeout(done, 5))
  finish(false)
  await working
  assert.equal(mailHome.noisy[0].email, first.email, 'and back when it did not go')

  await mailHome.dealWith(first, (ids) => mail.archiveThreads(ids))
  assert.ok(!mailHome.noisy.some((s) => s.email === first.email), 'archived: not noisy now')
  await undo.take()
  await mailHome.refresh({ quiet: true })
  assert.ok(
    mailHome.noisy.some((s) => s.email === first.email),
    'an Undo brings the row back with the mail',
  )

  // Put away: nothing moved, and off the list until they write again.
  await mailHome.dealWith(first, async () => true, { putAway: true })
  await mailHome.refresh({ quiet: true })
  assert.ok(!mailHome.noisy.some((s) => s.email === first.email), 'left off the list')
}

undo.clear()
await close()
console.log('mail-undo: all checks passed')
process.exit(0)
