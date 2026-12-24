// `lib/store/card-read.svelte.ts`: the read behind the Feed's and Mail's home
// cards -- shared while nothing is here, only the newest landing, and nothing
// landing after a reset.

import { load, makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const { module: lib, close } = await load('/src/lib/store/card-read.svelte.ts', { svelte: true })

const tick = () => new Promise((r) => setImmediate(r))
const asked = []
let landed = 0
const card = new lib.CardRead({
  read: () => new Promise((resolve, reject) => asked.push({ resolve, reject })),
  supported: () => true,
  landed: () => landed++,
})

// Three cards mounting ask once.
void card.ensureFresh()
void card.ensureFresh()
void card.refresh({ quiet: true })
check('a card ask and a quiet ask are a read each, and no more', asked.length, 2)
asked[0].resolve('old')
await tick()
check('a superseded answer does not land', [card.data, landed], [null, 0])
asked[1].resolve('new')
await tick()
check('the newest does', [card.data, landed, card.loading], ['new', 1, false])

await card.ensureFresh()
check('fresh for a minute', asked.length, 2)

void card.refresh({ quiet: true })
void card.refresh({ quiet: true })
check('with data, each quiet read is its own', asked.length, 4)
asked[3].reject(new Error('offline'))
await tick()
check('a failure keeps what was there', [card.data, card.error], ['new', 'offline'])
asked[2].resolve('late')
await tick()

void card.refresh()
card.reset()
asked[4].resolve('after the lock')
await tick()
check('nothing lands after a reset', [card.data, card.error, card.loading], [null, null, false])

void card.refresh()
check('loading with nothing to show', card.loading, true)
asked[5].resolve('again')
await tick()

// A read that begins covers a waiting one, where asked to.
for (const coversWaiting of [false, true]) {
  let reads = 0
  const other = new lib.CardRead({
    read: async () => ++reads,
    supported: () => true,
    coversWaiting,
  })
  other.refreshSoon(10)
  await other.refresh()
  await new Promise((r) => setTimeout(r, 40))
  check(`reads with coversWaiting ${coversWaiting}`, reads, coversWaiting ? 1 : 2)
}

const off = new lib.CardRead({ read: async () => 1, supported: () => false })
await off.refresh()
check('nothing is read where there is nothing to read', off.data, null)

await close()
finish('card-read')
