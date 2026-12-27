// The browser scene: Jatayu's own side panel (the extension, file for file, as
// lesson-browser.mjs runs it) beside an invented pool's page. One sequence,
// a picture for each film frame from the first key to the whole answer.
//
//   node capture/scenes/browser-pool.mjs [draft]   draft: every 12th frame
//
// The extension has no theme of its own: it follows the system, so dark here.

import { mkdirSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { done, SHOTS, writeJson } from '../lib.mjs'
import { BASE } from '../world.mjs'
import { openBrowser } from './lesson-browser.mjs'
import { PAGE } from './browser-pool-page.mjs'
import { ON_SCREEN } from '../../src/captions.ts'

// The scene's own marks, read as text: node cannot import the timeline.
const line = /id: 'browser'.*marks: \{([^}]*)\}/.exec(readFileSync(new URL('../../src/timeline.ts', import.meta.url), 'utf8'))[1]
const marks = Object.fromEntries([...line.matchAll(/(\w+): (\d+)/g)].map(([, k, v]) => [k, Number(v)]))
const draft = process.argv.includes('draft')

/** The window, in CSS px. From under the address bar, its right 760 is what the
 *  film goes in to (scenes/Browser.tsx). */
const W = 902
const H = 510
const TOP = 80
const PANEL = 360
const DPR = 3
const ADDRESS = 'https://piscinadocampo.example/lessons'

const b = await openBrowser({ dpr: DPR, now: '2026-12-08T17:20:00Z' })
const { page } = b
await page.setViewportSize({ width: W, height: H })
await page.emulateMedia({ colorScheme: 'dark' })
// The browser round the page is the film's own drawing: dark, like the system.
await page.addStyleTag({ content: `
  html, body { width: ${W}px; height: ${H}px; background: #111214; color: #e6e6e3 }
  .in { height: ${H - TOP}px } #panel { width: ${PANEL}px; border-left-color: #34363a }
  .tabs { color: #8d9096 } #tab { background: #26272b; color: #e6e6e3 } .tabs .dots i { background: #44464c }
  .bar { background: #26272b; border-color: #34363a; color: #a1a5aa }
  .bar .where { background: #17181a; color: #d5d6d3 } .bar .where svg { color: #8d9096 }
  #ext:hover, #ext.on { background: #3a3c42 }
` })
await page.context().route(`${BASE}/__site/piscinadocampo.example/**`, (r) => r.fulfill({ contentType: 'text/html', body: PAGE }))
await b.can(['ask'])
await b.go(ADDRESS)
await page.evaluate(() => {
  const icon = document.querySelector('#tab i')
  icon.style.background = '#0f7f93'
  icon.style.borderRadius = '9px'
})
await b.panel(true)
await page.mouse.move(2, 2)
await page.waitForTimeout(600)

const prompt = b.side.locator('#prompt')
await prompt.focus()

const ASK = ON_SCREEN.browserAsk
const words = ON_SCREEN.browserAnswer.split(/(?<= )/)
/** The first frame of the sequence, and the last: before it and after it the
 *  picture does not change. */
const from = marks.typeStart - 1
const to = marks.replied + 6

const dir = join(SHOTS, 'browser', 'pool')
rmSync(dir, { recursive: true, force: true })
mkdirSync(dir, { recursive: true })
let typed = 0
let sent = false
let looking = false
let said = 0
let over = false
for (let f = from; f <= to; f++) {
  const want = Math.max(0, Math.min(ASK.length, Math.floor(((f - marks.typeStart) * 12) / 30) + 1))
  if (!sent && want > typed) {
    await prompt.pressSequentially(ASK.slice(typed, want))
    typed = want
  }
  if (!sent && f >= marks.send) {
    await prompt.press('Enter')
    await b.asked()
    sent = true
  }
  // The panel's own words for a tool that reads what Jatayu keeps.
  if (!looking && f >= marks.send + 4) {
    await b.emit({ type: 'toolStarted', name: 'list_events' })
    looking = true
  }
  if (f >= marks.replyStart && said < words.length) {
    const n = Math.min(words.length, Math.ceil(((f - marks.replyStart + 1) / (marks.replied - marks.replyStart)) * words.length))
    if (n > said) await b.emit({ type: 'delta', text: words.slice(said, n).join('') })
    said = n
  }
  if (!over && f >= marks.replied + 2) {
    await b.over()
    over = true
  }
  if (draft && (f - from) % 12) continue
  // The dot beside "Thinking…" pulses in the film's time.
  await b.side.locator('body').evaluate((_, ms) => {
    for (const a of document.getAnimations()) {
      a.pause()
      a.currentTime = ms
    }
  }, (f - from) * (1000 / 30))
  await page.waitForTimeout(40)
  await page.screenshot({ path: join(dir, `${String(f - from).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 92 })
}
writeJson(join(dir, 'index.json'), { from, replyStart: marks.replyStart, frames: to - from + 1, width: W * DPR, height: H * DPR, dpr: DPR, top: TOP * DPR, close: 760 * DPR })
if (b.errors.length) throw new Error(b.errors.join('\n'))
console.log(dir, draft ? '(draft)' : '')
await done()
