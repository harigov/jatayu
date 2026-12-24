// The spoken reply's one-shot -- `mailwrite.writeOnNextCompose` -- is read
// once, only by the reply it was asked of, and does not outlive its moment.

import { load, makeCheck, stubBrowser } from './harness.mjs'

stubBrowser({ window: {}, localStorage: true, navigator: { userAgent: 'node' } })
const { module: m, close } = await load('/src/lib/mail/mailwrite.svelte.ts', { svelte: true })
const { mailwrite, WRITE_WAITS_MS } = m
const { check, ok, finish } = makeCheck()

const T = 5_000_000

check('nothing asked, nothing taken', mailwrite.takeWriteOnNextCompose('m1', T), null)

mailwrite.writeOnNextCompose('yes, Thursday works', 'm1', T)
ok('it waits', mailwrite.writeWaiting)
check('the reply to another message gets nothing', mailwrite.takeWriteOnNextCompose('m2', T), null)
check('and a new message nothing either', mailwrite.takeWriteOnNextCompose(null, T), null)
ok('it is still waiting for its own', mailwrite.writeWaiting)
check(
  'its own reply takes it',
  mailwrite.takeWriteOnNextCompose('m1', T + 100),
  'yes, Thursday works',
)
check('once', mailwrite.takeWriteOnNextCompose('m1', T + 200), null)
ok('and it is gone', !mailwrite.writeWaiting)

mailwrite.writeOnNextCompose('late', 'm1', T)
check('too late is nothing', mailwrite.takeWriteOnNextCompose('m1', T + WRITE_WAITS_MS + 1), null)
ok('and it is cleared', !mailwrite.writeWaiting)

mailwrite.writeOnNextCompose('dropped', 'm1', T)
mailwrite.dropWriteOnNextCompose()
check('dropped by the bar when the reply failed', mailwrite.takeWriteOnNextCompose('m1', T), null)

// The older flag is its own.
mailwrite.openPromptOnNextCompose = true
check('the prompt flag is separate', mailwrite.takeOpenPromptOnNextCompose(), true)
check('and read once', mailwrite.takeOpenPromptOnNextCompose(), false)

await close()
finish('mailwrite-oneshot')
