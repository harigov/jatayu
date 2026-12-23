// `lib/store/writes.ts`: what the close handshake waits for.

import { load, makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const { module: lib, close } = await load('/src/lib/store/writes.ts')

const writes = new lib.Writes()
let land, fail
const first = new Promise((r) => (land = r))
const second = new Promise((_, r) => (fail = r))
check('track hands back the write itself', writes.track(first) === first, true)
const refused = writes.track(second)
refused.catch(() => {})

let flushed = false
const flushing = writes.flush().then(() => (flushed = true))
const tick = () => new Promise((r) => setImmediate(r))
await tick()
check('waits while a write is out', flushed, false)
land(1)
await tick()
check('waits for every one', flushed, false)
fail(new Error('no'))
await flushing
check('a failed write does not fail the flush', flushed, true)
await writes.flush()

await close()
finish('writes')
