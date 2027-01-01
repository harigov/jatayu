#!/usr/bin/env node
// What a finger does, made with real touches on the mock backend, and whether
// it did it. `check.mjs` looks at screens; this drags them about.
//
//   node scripts/phone/gestures.mjs                 everything
//   node scripts/phone/gestures.mjs --only shell,mail/wide-message-fits
//   node scripts/phone/gestures.mjs --url http://localhost:5417   a dev server already running
//   node scripts/phone/gestures.mjs --out /tmp/gestures           a picture after each
//
// Chromium only, which is the one browser that can be sent a touch. The rules
// of each gesture are in `scripts/gestures.test.mjs`. See docs/mobile.md.

import { chromium } from 'playwright-core'
import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { openApp, settle, startVite } from './check.mjs'
import { GESTURES } from './gesture-cases.mjs'
import { SCENARIOS } from './scenarios.mjs'

const arg = (name) => {
  const i = process.argv.indexOf(`--${name}`)
  return i >= 0 ? process.argv[i + 1] : undefined
}
const only = arg('only')?.split(',')
const out = arg('out')
if (out) mkdirSync(out, { recursive: true })

const SIZE = { width: 393, height: 852 }
/** Pages at once: each draws a whole app. */
const AT_ONCE = Number(arg('at-once') ?? 4)

const server = arg('url') ? { url: arg('url'), stop() {} } : await startVite()
const browser = await chromium.launch()
let failed = 0

/** The screen a case begins on: one of `check.mjs`'s own, by `app/name`. */
function screen(from) {
  const [app, name] = from.split('/')
  const found = SCENARIOS[app]?.find((s) => s.name === name)
  if (!found) throw new Error(`no such screen: ${from}`)
  return { section: app, ...found }
}

/** One gesture, on a page of its own: what the last one left behind is not
 *  the next one's to find. */
async function run(app, { name, section = app, query = '', from, go }) {
  const start = from ? screen(from) : { section, query }
  const context = await browser.newContext({
    viewport: SIZE,
    hasTouch: true,
    isMobile: true,
    deviceScaleFactor: 2,
  })
  const page = await context.newPage()
  page.setDefaultTimeout(20_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()))
  let wrong = null
  try {
    // Long only for the first load, when the server is still making the app.
    page.setDefaultNavigationTimeout(40_000)
    await openApp(page, server.url, start.section, start.query)
    page.setDefaultNavigationTimeout(3000)
    await page.waitForTimeout(400)
    await start.run?.({ page, size: SIZE, settle: (ms) => settle(page, ms) })
    if (start.run) await page.waitForTimeout(400)
    wrong = (await go(page)) ?? null
  } catch (e) {
    wrong = e.message.split('\n').slice(0, 4).join(' ')
  }
  if (!wrong && errors.length) wrong = `said on the page: ${errors[0].slice(0, 300)}`
  if (wrong) failed++
  console.log(`${wrong ? 'FAIL' : 'ok  '} ${app}/${name}${wrong ? `: ${wrong}` : ''}`)
  if (out) await page.screenshot({ path: join(out, `${app}-${name}.png`) }).catch(() => {})
  await context.close()
}

const waiting = Object.entries(GESTURES)
  .flatMap(([app, cases]) => cases.map((one) => [app, one]))
  .filter(([app, { name }]) => !only || only.includes(app) || only.includes(`${app}/${name}`))
if (waiting.length === 0) {
  console.error(`no case is called ${arg('only')}`)
  process.exit(1)
}
await Promise.all(
  Array.from({ length: AT_ONCE }, async () => {
    for (let next = waiting.shift(); next; next = waiting.shift()) await run(...next)
  }),
)
await browser.close()
server.stop()
console.log(failed ? `${failed} gestures did not do what they should` : 'every gesture did')
process.exit(failed ? 1 : 0)
