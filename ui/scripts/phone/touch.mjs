// A finger, or two, sent through Chromium's own touch input, so the page sees
// the touches a phone would send and the browser decides for itself what is a
// scroll. Nothing else can be asked for that: see `gestures.mjs`.

const STEP_MS = 16

/** Put fingers on `page`. Each call is given and leaves the list of them. */
export async function hand(page) {
  const session = await page.context().newCDPSession(page)
  let points = []
  // The finger's own clock, which the page reads its speed from: a busy
  // computer sends these late, and a flick would turn into a slow drag.
  let now = Date.now() / 1000
  const send = (type) =>
    session.send('Input.dispatchTouchEvent', {
      type,
      timestamp: now,
      touchPoints: type === 'touchEnd' ? [] : points.map((p, id) => ({ ...p, id })),
    })
  return {
    async down(...at) {
      points = at
      await send('touchStart')
    },
    /** To these places, over `ms`, in steps as a finger goes. */
    async to(places, ms = 160) {
      const from = points
      const steps = Math.max(1, Math.round(ms / STEP_MS))
      for (let i = 1; i <= steps; i++) {
        points = places.map((p, n) => ({
          x: from[n].x + ((p.x - from[n].x) * i) / steps,
          y: from[n].y + ((p.y - from[n].y) * i) / steps,
        }))
        now += STEP_MS / 1000
        await send('touchMove')
        await page.waitForTimeout(STEP_MS)
      }
    },
    async up() {
      await send('touchEnd')
      points = []
    },
    wait(ms) {
      now += ms / 1000
      return page.waitForTimeout(ms)
    },
  }
}

/** One finger from `a` to `b`. Slow and stopped before it lifts, unless
 *  `flick`: then it is thrown. `hold` waits on `a` first. */
export async function swipe(page, a, b, { flick = false, hold = 0, ms } = {}) {
  const h = await hand(page)
  await h.down(a)
  if (hold) await h.wait(hold)
  await h.to([b], ms ?? (flick ? 60 : 260))
  if (!flick) await h.wait(140)
  await h.up()
}

/** Two fingers about `at`, `from` apart and then `to`. */
export async function pinch(page, at, from, to) {
  const h = await hand(page)
  const pair = (apart) => [
    { x: at.x - apart / 2, y: at.y },
    { x: at.x + apart / 2, y: at.y },
  ]
  await h.down(...pair(from))
  await h.to(pair(to), 260)
  await h.wait(60)
  await h.up()
}

export async function tapAt(page, at, times = 1) {
  const h = await hand(page)
  for (let i = 0; i < times; i++) {
    if (i) await h.wait(70)
    await h.down(at)
    await h.wait(30)
    await h.up()
  }
}

/** The middle of the first match, or `dx`, `dy` of the way across it. */
export async function spot(locator, dx = 0.5, dy = 0.5) {
  const box = await locator.first().boundingBox()
  if (!box) throw new Error(`not on the screen: ${locator}`)
  return { x: box.x + box.width * dx, y: box.y + box.height * dy }
}
