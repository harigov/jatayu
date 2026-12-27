// The tablet scene: The Hound of the Baskervilles in the reader on an iPad on
// its side, and Jatayu beside the page, asked who Mortimer is. Run from
// launch/video:
//
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/tablet-book.mjs
//
// DRAFT=1 takes the stills only, into ~/.cache/jatayu-film4/work/tablet.
//
// The app is the mobile shell (`?mobile`) at 1080x810, which is wide enough for
// the desktop layout, on the roll call's world with the book's own words
// (media-book.mjs). The question is really typed; the reply is streamed through
// agent.beginSpoken/applySpoken, never by Enter (the mock's canned answer).

import { mkdirSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { BASE, DAYS, PUBLIC, installHelpers, sequence, settle, shot } from '../lib.mjs'
import { BOOK_EDITS } from './media-book.mjs'
import { eagletReady, holdAnimations, holdClock, releaseAnimations, tick } from './media-stage.mjs'
import { MOBILE_CSS, closeMobile, mobileBrowser } from './mobile-stage.mjs'
import { checkStage, quietShell, stageWorld } from './rollcall-stage.mjs'

// The film's own words, so the question is written in one place.
const ASK = /tabletAsk: '([^']+)'/.exec(readFileSync(join(PUBLIC, '../src/captions.ts'), 'utf8'))[1]

const DRAFT = Number(process.env.DRAFT || 0)
const SCENE = 'tablet'
// A 10.2-inch iPad: its page and Jatayu's panel fit the film's close framing.
const VIEW = { width: 1080, height: 810 }

// Right about the book as well as the page: in it he does not ask Holmes to
// look into the death, he asks what he should do now.
const ANSWER =
  'Dr. Mortimer is a country doctor from Devonshire. He brought Holmes the old Baskerville legend.'

const RAIL = 'aside[aria-label="Jatayu"]'
const COMPOSER = `${RAIL} textarea`
const AGENT = '/src/lib/assistant/agent.svelte.ts'

async function openTablet() {
  const context = await (await mobileBrowser()).newContext({
    viewport: VIEW,
    screen: VIEW,
    deviceScaleFactor: 2,
    isMobile: true,
    hasTouch: true,
    timezoneId: 'Europe/Lisbon',
    locale: 'en-GB',
    colorScheme: 'dark',
    reducedMotion: 'no-preference',
  })
  await context.clock.install({ time: new Date(DAYS.tuesday) })
  // No status bar: the desktop layout a tablet gets leaves no strip for one.
  await context.addInitScript(() => {
    try {
      localStorage.setItem('jatayu.theme', 'dusk')
      // The Library's own sidebar folded away: the book and Jatayu have the screen.
      localStorage.setItem('jatayu.sidebar.folded', '["library"]')
    } catch {}
  })
  await stageWorld(context, { book: BOOK_EDITS })
  const page = await context.newPage()
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(`${BASE}/?theme=dusk&mobile&section=library&unlocked`, { waitUntil: 'domcontentloaded', timeout: 120_000 })
  await page.addStyleTag({ content: `${MOBILE_CSS} .tooltip, .toast, .hint:has(kbd) { display: none !important; }` })
  await page.locator('.shell').first().waitFor({ timeout: 180_000 })
  checkStage(context)
  await quietShell(page)
  await installHelpers(page)
  await settle(page, 800)
  return { page, errors, close: () => context.close() }
}

/** Where the first "Mortimer" in view is on the page (CSS px). */
const mortimer = (page) =>
  page.evaluate((RAIL) => {
    const walker = document.createTreeWalker(document.querySelector('.flow'), NodeFilter.SHOW_TEXT)
    const left = document.querySelector(RAIL).getBoundingClientRect().left
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const at = n.textContent.indexOf('Mortimer')
      if (at < 0) continue
      const range = document.createRange()
      range.setStart(n, at)
      range.setEnd(n, at + 'Mortimer'.length)
      const r = range.getBoundingClientRect()
      if (r.top > 90 && r.bottom < innerHeight - 30 && r.left < left) return { x: r.left, y: r.top, w: r.width, h: r.height }
    }
    return null
  }, RAIL)

/** `beats[i]` runs before frame i; the page's clock and animations move 1/30 s a frame. */
async function film(page, name, frames, beats, marks) {
  await holdClock(page)
  await holdAnimations(page)
  const step = (i) => Math.round(((i + 1) * 1000) / 30) - Math.round((i * 1000) / 30)
  try {
    await sequence(
      page,
      SCENE,
      name,
      frames,
      async (i) => {
        if (beats[i]) await beats[i]()
        await page.clock.runFor(step(i))
        await tick(page, i === 0 ? 0 : step(i))
      },
      { marks, settleMs: 20 },
    )
  } finally {
    await releaseAnimations(page)
    await page.clock.resume()
  }
}

async function still(page, name, marks) {
  if (DRAFT) {
    const dir = join(homedir(), '.cache/jatayu-film4/work/tablet')
    mkdirSync(dir, { recursive: true })
    await page.screenshot({ path: join(dir, `${name}.png`) })
    return
  }
  await holdClock(page)
  await page.clock.runFor(34)
  await shot(page, SCENE, name, { marks })
  await page.clock.resume()
}

async function main() {
  const { page, errors, close } = await openTablet()
  // The Hound on the shelf, opened in the reader at Chapter II with the contents
  // put away; a fresh conversation; Jatayu opened by the reader's Ask.
  const opened = await page.evaluate(async (AGENT) => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { reader } = await window.__jl.mod('/src/lib/reader/reader.svelte.ts')
    const { agent } = await window.__jl.mod(AGENT)
    const { library } = await window.__jl.mod('/src/lib/library/library.svelte.ts')
    const listed = await api.listFiles({ text: 'Hound', kinds: ['document'] })
    const file = (listed.files ?? listed)[0]
    const item = await api.createItemFromFile(file.id)
    await library.refresh?.()
    await reader.openFile(file.id, { item: item.id, section: 2 })
    reader.panel = null
    await agent.loadSettings()
    await agent.startThread()
    const hits = await api.searchDocument(file.id, 'Mortimer')
    return { name: file.name, hits: (hits.hits ?? hits).length }
  }, AGENT)
  await settle(page, 1200)
  await page.evaluate(async () => (await window.__jl.mod('/src/lib/reader/reader.svelte.ts')).reader.ask())
  await settle(page, 600)
  await eagletReady(page)

  const word = await mortimer(page)
  if (!word) throw new Error('"Mortimer" is not on the page')
  const marks = { rail: RAIL, composer: COMPOSER, mortimer: word }
  await page.locator(COMPOSER).click()
  await still(page, 'reading', marks)

  // 12 characters a second.
  const chars = [...ASK]
  const typing = {}
  chars.forEach((ch, k) => (typing[Math.round(k * 2.5)] = () => page.keyboard.type(ch)))
  if (!DRAFT) await film(page, 'typing', Math.round(chars.length * 2.5) + 2, typing, marks)
  else await page.keyboard.type(ASK)
  await still(page, 'typed', marks)
  // The panel with nothing in it: what the film shows between the empty chat's
  // words going and the question coming, so that one never lies over the other.
  await page.addStyleTag({ content: `${RAIL} .hello { visibility: hidden }` })
  await still(page, 'cleared', marks)

  const apply = (event) => page.evaluate(async ({ AGENT, event }) => (await window.__jl.mod(AGENT)).agent.applySpoken(event), { AGENT, event })
  const send = () =>
    page.evaluate(
      async ({ AGENT, ASK, COMPOSER }) => {
        const box = document.querySelector(COMPOSER)
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(box, '')
        box.dispatchEvent(new Event('input', { bubbles: true }))
        const { agent } = await window.__jl.mod(AGENT)
        agent.beginSpoken(ASK)
        agent.applySpoken({ type: 'started', messageId: 'film-tablet-1' })
      },
      { AGENT, ASK, COMPOSER },
    )
  const places = Math.min(10, opened.hits || 0)
  const summary = `${places} ${places === 1 ? 'place' : 'places'} in ${opened.name} for "Mortimer"`
  // Frame 0 is the send (film frame `send`). The film pushes in for the first
  // first frames, so the answer's words run from frame 42 to 72.
  const words = ANSWER.split(/(?<= )/)
  const reply = {
    0: send,
    4: () => apply({ type: 'toolStarted', callId: 'film-sd', name: 'search_document', arguments: { query: 'Mortimer' } }),
    34: () => apply({ type: 'toolFinished', callId: 'film-sd', name: 'search_document', ok: true, summary }),
  }
  words.forEach((w, k) => {
    const f = 42 + Math.round((k * 30) / (words.length - 1))
    const was = reply[f]
    reply[f] = async () => {
      if (was) await was()
      await apply({ type: 'delta', text: w })
    }
  })
  reply[74] = () => apply({ type: 'finished', messageId: 'film-tablet-1' })
  const after = { ...marks, question: `${RAIL} article.turn.user`, reply: `${RAIL} article.turn.assistant` }
  if (!DRAFT) await film(page, 'reply', 100, reply, after)
  else {
    for (let i = 0; i < 100; i++) if (reply[i]) await reply[i]()
  }
  await settle(page, 800)
  await still(page, 'answered', after)
  console.log('[tablet] errors', errors)
  await close()
}

try {
  await main()
} finally {
  await closeMobile()
}
