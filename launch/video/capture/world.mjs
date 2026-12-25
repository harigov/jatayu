// The world the lessons are filmed in: the app's own demo data, with the
// names of real companies and the demo's own people swapped for Sam
// Weatherby's life in Lisbon. Done to the mock's modules as the browser asks
// for them, so product code is never touched and every lesson shows the same
// invented people.
//
// The dev server is a frozen copy of the app (see lessons/README.md), so what
// is filmed does not change under a take.

import { browser, FILM_CSS, settle } from './lib.mjs'
import { sam } from './sam/index.mjs'

export const BASE = process.env.JL_URL || 'http://127.0.0.1:5461'

/** The lessons' week. Monday 7 December 2026, twenty past eight, is "now"
 *  unless a lesson says otherwise. */
export const NOW = '2026-12-07T08:20:00Z'

/** Longest first where one name holds another. A lesson adds its own with
 *  `rewrites`, which run before these. */
export const NAMES = [
  ['MIT Technology Review', 'The Workbench Review'],
  ['The Economist', 'The Harbour Review'],
  ['economist.example.com', 'harbour.example.com'],
  ['economist.com', 'harbourreview.example'],
  ['Hacker News', 'Maker Weekly'],
  ['news.ycombinator.com', 'makerweekly.example'],
  ['Show HN: ', ''],
  ['TLDR', 'The Short List'],
  ['Google Chrome', 'Browser'],
  ['Personal Gmail', 'Studio'],
  ['me@gmail.com', 'sam@studio.weatherby.example.com'],
  ['me@fastmail.com', 'sam@weatherby.example.com'],
  ['<p>Sent from Fastmail</p>', ''],
  ['Fastmail', 'Personal', /mock-(db|mail|mailwrite)\.ts/],
  // What Listen reads of Petra's conversation.
  ['Petra wrote to confirm lunch on Thursday.', 'Petra’s team picked cover B, the girl with the lantern.', /mock-listen/],
  ['She suggests half past twelve at the place by the station.', 'They need the finished file by Thursday at noon.', /mock-listen/],
  ['She also asks whether you can bring the draft agenda.', 'The title should sit higher, with twelve millimeters for the spine.', /mock-listen/],
  // The journal the assistant keeps goes by the assistant's name.
  ["Robin's journal", 'Jatayu’s journal', /mock-db/],
  ['Netflix', 'Lumen TV'],
  ['NETFLIX', 'LUMEN TV'],
  ['Spotify', 'Tidepool'],
  ['SPOTIFY', 'TIDEPOOL'],
  ['BLUE BOTTLE', 'PARADE'],
  ['Blue Bottle', 'Parade'],
  ['AMAZON', 'MARKET'],
  ['Amazon', 'Market'],
  ['GitHub', 'Workshop'],
  ['YouTube', 'Channel'],
  ['Acme', 'Casa Verde'],
  ['ACME', 'CASA VERDE'],
]

// Only what is between quotes is swapped: `ACME` is also the name of a const.
const QUOTED = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`/g
const swap = (body, swaps, file) => {
  const mine = swaps.filter(([, , where]) => !where || where.test(file))
  return body.replace(QUOTED, (lit) => (lit[0] === '/' ? lit : mine.reduce((l, [a, b]) => (typeof a === 'string' ? l.replaceAll(a, b) : l.replace(a, b)), lit)))
}

/** Every demo command passes here first: a lesson's `answers` may give its
 *  own, and an assistant's turn is played by the lesson (`t.turn`). */
const WRAP = `
export const mockInvoke = async (cmd, args = {}) => {
  const f = window.__jlAnswers?.[cmd]
  if (cmd !== 'bootstrap' && f) return f(args, () => __mockInvoke(cmd, args))
  return __mockInvoke(cmd, args)
}
export const mockSendMessage = async (conversationId, prompt, onScreen, attachments, files, onEvent) => {
  const turns = window.__jlTurns
  if (!turns?.waiting) return __mockSendMessage(conversationId, prompt, onScreen, attachments, files, onEvent)
  turns.waiting = false
  const now = new Date().toISOString()
  let c = conversations.find((x) => x.id === conversationId)
  if (!c) conversations.push((c = { id: conversationId, title: '', createdAt: now, updatedAt: now }))
  c.title ||= turns.title ?? prompt.split(/\\s+/).slice(0, 6).join(' ')
  const base = { conversationId, toolCalls: [], toolCallId: null, failed: false, createdAt: now }
  agentMessages.push({ ...base, id: 'msg-u' + takeId(), role: 'user', content: prompt, ...(attachments.length ? { attachments } : {}), ...(files.length ? { files } : {}) })
  const messageId = 'msg-a' + takeId()
  await new Promise((resolve) => {
    turns.now = { onEvent, messageId, text: '', keep: agentMessages, base, resolve }
    onEvent({ type: 'started', messageId })
  })
}
`

/** A server that several takes share drops a request now and then. */
async function insist(ask, times = 4) {
  for (let n = 1; ; n++) {
    try {
      return await ask()
    } catch (e) {
      if (n >= times || !/ECONNRESET|hang up|ECONNREFUSED|ERR_CONNECTION|ERR_EMPTY_RESPONSE/.test(e.message)) throw e
      await new Promise((r) => setTimeout(r, 700 * n))
    }
  }
}

/** The names the app knows its parts by (APPS in ui/src/lib/apps.ts): Home is
 *  `overview` and Tasks `todo`. It opens the Journal for any other. */
const SECTIONS = ['overview', 'notes', 'todo', 'calendar', 'library', 'mail', 'feed', 'money', 'screentime', 'files', 'health', 'practice', 'assistant', 'journal']

/**
 * A page of the app in the lessons' world.
 * o: { now, section, theme='light', viewport, dpr, entry='/', query, unlocked,
 *      rewrites: [[from, to, only-in-files-matching?]...] (string or RegExp),
 *      answers: { command: async (args, was) => ... } (run in the page; `was()`
 *        is the demo's own answer),
 *      append: { 'mock-tasks.ts': 'code added to the end of that module' },
 *      sam: options for the parts of Sam's life, by name ({ mail: { tidy: false } }),
 *        or false for the demo as it comes,
 *      badge: true to keep the count of new things on the Assistant's icon,
 *      appsOff: the apps switched off (['practice']),
 *      wait: ms before the first picture (2500; Home and Health want 5000),
 *      init, tz, locale, mobile }
 */
export async function openWorld(o = {}) {
  if (o.section && !SECTIONS.includes(o.section)) throw new Error(`no app is called “${o.section}”: ${SECTIONS.join(', ')}`)
  const b = await browser()
  const context = await b.newContext({
    viewport: o.viewport ?? { width: 1280, height: 800 },
    deviceScaleFactor: o.dpr ?? 2.25,
    timezoneId: o.tz ?? 'Europe/Lisbon',
    locale: o.locale ?? 'en-US',
    colorScheme: (o.theme ?? 'light') === 'light' ? 'light' : 'dark',
    reducedMotion: 'no-preference',
    hasTouch: !!o.mobile,
    isMobile: !!o.mobile,
  })
  context.setDefaultTimeout(30000)
  await context.clock.setFixedTime(new Date(o.now ?? NOW))
  await context.addInitScript(`(() => {
    let seed = 42
    Math.random = () => {
      seed = (seed + 0x6d2b79f5) | 0
      let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296
    }
    try { localStorage.setItem('jatayu.theme', ${JSON.stringify(o.theme ?? 'light')}) } catch {}
  })()`)
  const life = o.sam === false ? { answers: {}, append: {}, rewrites: [] } : sam(o.sam ?? {})
  const off = o.appsOff ?? ['practice']
  const answers = {
    // Nothing new in the assistant, unless a lesson is about it.
    ...(o.badge ? {} : { unseen_runs: 'async () => 0', unseen_jobs: 'async () => 0', unseen_proposals: 'async () => 0' }),
    // Set up long ago, with the apps Sam has no use for switched off: an app
    // bar with all of them is taller than the window.
    setup_progress: `async () => (${JSON.stringify({ done: [], skipped: [], finished: true, dismissed: true, audience: 'justMe', devices: true, appsOff: off })})`,
    ...life.answers,
    ...(o.answers ?? {}),
  }
  await context.addInitScript(`window.__jlAnswers = { ${Object.entries(answers).map(([k, f]) => `${JSON.stringify(k)}: ${f}`).join(', ')} }`)
  if (o.init) await context.addInitScript(o.init)
  const append = { ...life.append }
  for (const [file, code] of Object.entries(o.append ?? {})) append[file] = (append[file] ?? '') + '\n' + code
  const swaps = [...(o.rewrites ?? []), ...life.rewrites, ...NAMES]
  await context.route(/\/src\/(lib\/mock|panel)\/mock[\w-]*\.ts/, async (route) => {
    const r = await insist(() => route.fetch())
    let body = await r.text()
    const file = new URL(route.request().url()).pathname.split('/').pop()
    body = swap(body, swaps, file)
    if (file === 'mock.ts') {
      const before = body
      body = body.replace(/export const mockInvoke\b/, 'const __mockInvoke').replace(/export async function mockSendMessage\b/, 'async function __mockSendMessage')
      if ((before.match(/export (const mockInvoke|async function mockSendMessage)\b/g) ?? []).length !== 2) throw new Error('mock.ts has changed: the lessons cannot answer its commands')
      body += WRAP
    }
    if (append[file]) body += append[file]
    await route.fulfill({ response: r, body })
  })
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  const q = new URLSearchParams({ theme: o.theme ?? 'light', ...(o.query ?? {}) })
  if (o.section) q.set('section', o.section)
  if (o.mobile) q.set('mobile', '')
  if (o.unlocked !== false) q.set('unlocked', '')
  const entry = o.entry ?? '/'
  await insist(() => page.goto(`${BASE}${entry}${entry.includes('?') ? '&' : '?'}${q.toString().replace(/=(&|$)/g, '$1')}`, {
    waitUntil: 'domcontentloaded',
    timeout: 90000,
  }))
  await page.addStyleTag({ content: FILM_CSS + '\n* { caret-color: transparent !important; }' })
  await page.evaluate(() => {
    window.__jl = {
      /** One of the app's own modules, by the URL the page used, so its state
       *  is the one on screen. */
      async mod(path) {
        const used = performance.getEntriesByType('resource').map((e) => e.name).find((n) => new URL(n).pathname === path)
        return import(used ?? path)
      },
    }
  })
  await settle(page, o.settle ?? 900)
  // A vault that has a recovery code: the offer to make one is for later.
  await page.evaluate(() => [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'No thanks')?.click()).catch(() => {})
  return { context, page, errors, close: () => context.close() }
}
