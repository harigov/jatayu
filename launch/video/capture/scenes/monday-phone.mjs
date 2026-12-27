// Scene `monday`, on the phone: Lantern playing on the player's page, then
// talking to Jatayu about it, and the journal entry it speaks of. The real app
// in the phone layout at 3x (1170x2532). Run from launch/video:
//
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/monday-phone.mjs [playing] [talk] [journal]
//
// Writes public/shots/monday-phone/ and monday-phone.manifest.json:
//   playing  the player's page, the time running; `ask` is where the finger
//            goes. Frame i is film frame 2i, to the tap
//   talk     voice mode, from the tap to the end of the scene: listening, what
//            is heard, the reply word by word with the voice, the second turn.
//            Frame i is film frame TAP + 2i
//   journal  still: the entry of 9 November, with the rect `entry`
// The film frames of the voice lines are read from the timeline, so a moved cue
// is shot again and stays in time.

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { PUBLIC, SHOTS, rects as rectsAt, settle, writeJson } from '../lib.mjs'
import { openPhone, closeMobile, mobileBrowser, PHONE, PHONE_DPR, EDGES } from './mobile-stage.mjs'
import { LANTERN } from './rollcall-stage.mjs'
import { lanternPng } from './rollcall-art.mjs'
import { rewrite, checkRewrites, VOICE_EDITS } from './media-stage.mjs'

const SCENE = 'monday-phone'
const DIR = join(SHOTS, SCENE)
const MANIFEST = join(SHOTS, `${SCENE}.manifest.json`)
const BEAT = 'Monday: the podcast, then talking to Jatayu'
const only = new Set(process.argv.slice(2))
const want = (s) => only.size === 0 || only.has(s)

// ── The film's frames ────────────────────────────────────────────────────

const film = readFileSync(join(PUBLIC, '../src/timeline.ts'), 'utf8').split('export const SOCIAL')[0]
const monday = film.slice(film.indexOf("id: 'monday'"), film.indexOf("id: 'browser'"))
const num = (re) => {
  const m = monday.match(re)
  if (!m) throw new Error(`timeline.ts: monday has no ${re}`)
  return Number(m[1])
}
const cue = (id) => num(new RegExp(`id: '${id}', at: (\\d+)`))
const spoken = (id) => {
  const { words } = JSON.parse(readFileSync(join(PUBLIC, 'audio/vo', `${id}.json`), 'utf8'))
  return { starts: words.map((w) => Math.round(w.start * 30)), end: Math.ceil(words.at(-1).end * 30) }
}

const END = num(/duration: (\d+)/)
/** The finger on Ask: the rail is there from the next frame. */
const TAP = num(/voiceStart: (\d+)/)

const SAM_1 = 'Were the Stoics really all about control?'
const J_1 = 'Mostly. Though Seneca leans more on time than control. You wrote about Seneca and time in your journal last month.'
const SAM_2 = 'Hm. Bring that up with Ana on Thursday.'
const J_2 = 'Added. It’ll be on your brief for Thursday.'
const POINT = 'Seneca: time, not control'
/** Where Sam has got to when the finger lands. */
const AT_MS = 18 * 60_000 + 40_000

const RAIL = 'aside[aria-label="Jatayu"]'
const PANEL = 'aside.panel[aria-label="Player"]'
const PLAYER = '/src/lib/player/player.svelte.ts'
const AGENT = '/src/lib/assistant/agent.svelte.ts'
const MOCKVOICE = '/src/lib/mock/mock-voice.ts'

// The rail's head is laid over the top of the sheet and, on a phone, over the
// status bar with it; the thread already leaves it the room below. The hint
// under the chip is a first-time one.
const CSS = `
  [data-phone] ${RAIL}.floating .head { top: var(--safe-top) !important; }
  ${RAIL} p.hint { display: none !important; }
`

const manifest = []
const add = (entry) => manifest.push({ beat: BEAT, scene: SCENE, ...entry })

/** Hold every CSS animation at film time `t` ms. */
const hold = (page, t) =>
  page.evaluate((t) => {
    const seen = (window.__filmSeen ??= new WeakMap())
    for (const a of document.getAnimations()) {
      const end = Number(a.effect?.getComputedTiming().endTime ?? 0)
      if (!seen.has(a)) seen.set(a, end === Infinity ? t - 36_000 : t)
      const at = t - seen.get(a)
      if (end !== Infinity && at >= end) a.finish()
      else {
        a.pause()
        a.currentTime = at
      }
    }
  }, t)

/** A sequence at 15 a second: `step(film)` is given the film frame of each. */
async function take(page, name, from, to, step, { marks = {}, note = '' } = {}) {
  const dir = join(DIR, name)
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  const frames = Math.ceil((to - from) / 2)
  const found = {}
  for (let i = 0; i < frames; i++) {
    if (i > 0) await page.clock.runFor(i % 3 === 0 ? 66 : 67)
    await step(from + 2 * i)
    await hold(page, Math.round((i * 2000) / 30))
    await page.screenshot({ path: join(dir, `${String(i).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 92, animations: 'allow', caret: 'hide' })
    if (i === 0) Object.assign(found, await rectsAt(page, marks, PHONE_DPR))
  }
  writeFileSync(
    join(dir, 'index.json'),
    JSON.stringify({ frames, fps: 15, ext: 'jpg', width: PHONE.width * PHONE_DPR, height: PHONE.height * PHONE_DPR, dpr: PHONE_DPR, edges: EDGES, rects: found, note }, null, 2),
  )
  add({ name, kind: 'sequence', frames, shows: note, rects: Object.keys(marks) })
}

/** The page's clock stopped a little ahead of where it is. */
const stopClock = async (page) => page.clock.pauseAt((await page.evaluate(() => Date.now())) + 500)

/** A still's size and rects, the rects given in CSS px. */
const writeStill = (name, css) => {
  const k = PHONE_DPR
  const scaled = Object.fromEntries(Object.entries(css).map(([n, r]) => [n, { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }]))
  writeFileSync(join(DIR, `${name}.json`), JSON.stringify({ width: PHONE.width * k, height: PHONE.height * k, dpr: k, edges: EDGES, rects: scaled }, null, 2))
}

// ── The player, then the voice ───────────────────────────────────────────

async function talking() {
  const art = await lanternPng(await mobileBrowser(), 800)
  const { page, context, errors, close } = await openPhone({
    day: 'monday',
    section: 'feed',
    ticking: true,
    css: CSS,
    stage: { lantern: art.dataUrl },
    before: (c) => rewrite(c, 'mock-voice.ts', VOICE_EDITS),
  })
  await page.evaluate(async (AGENT) => {
    window.__jlQuietVoice = true
    const { agent } = await window.__jl.mod(AGENT)
    await agent.loadSettings()
    await agent.startThread()
    if (agent.open) await agent.toggle()
    const { feed } = await window.__jl.mod('/src/lib/feed/feed.svelte.ts')
    await feed.open('st-17')
  }, AGENT)
  // As a person does: Play on the episode, back to the list, and the strip
  // along the foot opens the player.
  const play = page.locator('article.story').getByRole('button', { name: /^(Play|Resume)$/ }).first()
  await play.waitFor()
  await settle(page, 600)
  await play.tap()
  await page.waitForFunction(async (P) => (await window.__jl.mod(P)).player.playing, PLAYER)
  await settle(page, 600)
  await page.getByRole('button', { name: /^Back/ }).first().tap()
  await settle(page, 900)
  await page.getByRole('button', { name: /^Open the player/ }).tap()
  await page.locator(PANEL).waitFor()
  await settle(page, 1200)
  checkRewrites(context)

  // The sheet is a shade short of solid and the list would print through it.
  await page.evaluate((sel) => {
    const hidden = (window.__filmHidden = [])
    for (let el = document.querySelector(sel); el && !el.matches('.shell, body'); el = el.parentElement)
      for (const other of el.parentElement.children)
        if (other !== el && !other.id.startsWith('film-')) {
          hidden.push([other, other.style.visibility])
          other.style.visibility = 'hidden'
        }
  }, PANEL)
  // The mock's sound is a silent stand-in: it is held, and the player's own
  // state is moved at film speed.
  await page.evaluate(async (ms) => {
    const el = document.querySelector('audio, video')
    el.pause()
    el.currentTime = ms / 1000
    el.addEventListener('timeupdate', (e) => e.stopImmediatePropagation(), true)
  }, AT_MS)
  const setAt = (ms) =>
    page.evaluate(
      async ({ P, ms, dur }) => {
        const { player } = await window.__jl.mod(P)
        Object.assign(player, { positionMs: ms, durationMs: dur, playing: true, buffering: false })
      },
      { P: PLAYER, ms: Math.round(ms), dur: LANTERN.durationMs },
    )
  await setAt(AT_MS - (TAP * 1000) / 30)
  await settle(page, 600)
  await stopClock(page)
  if (want('playing'))
    await take(page, 'playing', 0, TAP + 2, (f) => setAt(AT_MS - ((TAP - f) * 1000) / 30), {
      marks: { ask: `${PANEL} button[aria-label="Ask about this"]`, panel: PANEL },
      note: 'The player’s page on the phone: Lantern, “Seneca and the shortness of life”, the time running up to 18:40.',
    })
  if (!want('talk')) return close()

  await setAt(AT_MS)
  await page.clock.resume()
  await page.evaluate(() => window.__filmHidden.forEach(([el, was]) => (el.style.visibility = was)))
  // Really playing again, so that voice mode pauses it, as it does.
  await page.evaluate(() => document.querySelector('audio, video').play())
  await page.locator(PANEL).getByRole('button', { name: 'Ask about this' }).tap()
  await page.locator(`${RAIL} .voice .label`, { hasText: 'Listening' }).waitFor()
  // The bird is built in a quiet moment.
  await settle(page, 6000)
  await page.evaluate(
    async ({ P, ms }) => {
      const { player } = await window.__jl.mod(P)
      if (player.playing) throw new Error('voice mode did not pause the episode')
      player.positionMs = ms
    },
    { P: PLAYER, ms: AT_MS },
  )
  await stopClock(page)

  const emit = (ev) => page.evaluate(async ({ M, ev }) => (await window.__jl.mod(M)).mockVoiceEmit(ev), { M: MOCKVOICE, ev })
  const agent = (event) => emit({ type: 'agent', event })
  const state = (s) => emit({ type: 'state', state: s })
  const events = []
  const at = (f, run) => events.push([f, run])

  /** One exchange: Sam's line ends, it is heard, a tool runs, and the reply's words come with the voice. */
  const turn = ({ sam, line, question, messageId, tool, reply, answer }) => {
    const s = spoken(line)
    const j = spoken(reply)
    const said = cue(line)
    const speaks = cue(reply)
    at(said, () => state('hearing'))
    at(said + s.end + 2, () => state('understanding'))
    at(speaks - 18, async () => {
      await emit({ type: 'heard', text: question })
      await state('thinking')
      await agent({ type: 'started', messageId })
    })
    at(speaks - 12, () => agent({ type: 'toolStarted', callId: sam, name: tool.name, arguments: tool.args }))
    at(speaks - 2, () => agent({ type: 'toolFinished', callId: sam, name: tool.name, ok: true, summary: tool.summary }))
    at(speaks, () => state('speaking'))
    answer.split(/(?<= )/).forEach((text, k) => at(speaks + j.starts[k], () => agent({ type: 'delta', text })))
    at(speaks + j.starts.at(-1) + 4, () => agent({ type: 'finished', messageId }))
    at(speaks + j.end + 6, () => state('listening'))
  }
  turn({
    sam: 'film-s1',
    line: 's02_stoics',
    question: SAM_1,
    messageId: 'film-mon-1',
    tool: { name: 'search', args: { query: 'Seneca time' }, summary: '1 result' },
    reply: 'j03_seneca',
    answer: J_1,
  })
  turn({
    sam: 'film-tp',
    line: 's03_bringup',
    question: SAM_2,
    messageId: 'film-mon-2',
    tool: { name: 'add_talking_point', args: { person: 'Ana', point: POINT }, summary: `created talking point ${POINT}` },
    reply: 'j04_added',
    answer: J_2,
  })
  events.sort((a, b) => a[0] - b[0])
  let next = 0
  await take(
    page,
    'talk',
    TAP,
    END,
    async (f) => {
      while (next < events.length && events[next][0] <= f + 1) await events[next++][1]()
    },
    {
      marks: { voiceBar: `${RAIL} .voice` },
      note: 'Voice mode over the Feed: listening, “Were the Stoics…”, the search, the reply word by word; “Bring that up with Ana…”, the talking point, “Added…”.',
    },
  )
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

// ── The journal entry ────────────────────────────────────────────────────

async function journal() {
  const { page, errors, close } = await openPhone({ day: 'monday', section: 'journal' })
  await page.evaluate(async () => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    await app.ensureEntries()
    // Journal colours are the person's to pick; this one reads clearly on Dusk.
    const reading = (app.journals ?? []).find((j) => j.id === 'j-notes')
    if (reading) await api.saveJournal({ ...JSON.parse(JSON.stringify(reading)), color: '#f2a54a' })
    const fresh = await api.newEntry('j-notes')
    const when = '2026-11-09T21:40:00.000Z'
    await api.saveEntryForce({
      ...fresh,
      journalId: 'j-notes',
      title: 'Seneca on time',
      body: {
        type: 'doc',
        content: [
          'We guard our money and give our time away to anyone who asks. I do it too.',
          'Counted this week honestly: maybe nine hours of real drawing. The rest went to email and saying yes.',
          'Trying something: mornings until one are for the work, and nobody gets them by default.',
        ].map((text) => ({ type: 'paragraph', content: [{ type: 'text', text }] })),
      },
      localDate: '2026-11-09',
      tz: 'Europe/Lisbon',
      createdAt: when,
      updatedAt: when,
      tags: ['reading'],
      starred: false,
      attachments: [],
    })
    await app.refreshStatus()
    await app.refreshJournals()
    await app.selectJournal('j-notes')
    await app.refreshEntries()
  })
  await settle(page, 900)
  await page.getByText('Seneca on time').first().tap()
  await page.locator('.ProseMirror', { hasText: 'nobody gets them' }).waitFor()
  await settle(page, 900)
  // The date line to the foot of the first paragraph, which is all the film shows.
  const entry = await page.evaluate(() => {
    const body = [...document.querySelectorAll('.ProseMirror')].find((e) => e.textContent.includes('nobody gets them'))
    const date = [...document.querySelectorAll('.shell *')].find((e) => e.children.length === 0 && e.textContent.includes('9 November 2026'))
    const top = date.getBoundingClientRect()
    const b = body.getBoundingClientRect()
    const first = body.firstElementChild.getBoundingClientRect()
    return { x: Math.min(b.left, top.left), y: top.top, w: b.width, h: first.bottom - top.top }
  })
  mkdirSync(DIR, { recursive: true })
  await page.screenshot({ path: join(DIR, 'journal.png'), animations: 'disabled', caret: 'hide' })
  writeStill('journal', { entry })
  add({ name: 'journal', kind: 'still', shows: 'The journal entry of 9 November, “Seneca on time”, open on the phone', rects: ['entry'] })
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

try {
  if (want('playing') || want('talk')) await talking()
  if (want('journal')) await journal()
} finally {
  await closeMobile()
}

const old = existsSync(MANIFEST) ? JSON.parse(readFileSync(MANIFEST, 'utf8')) : []
const names = new Set(manifest.map((e) => e.name))
writeJson(MANIFEST, [...old.filter((e) => !names.has(e.name)), ...manifest])
console.log(`  ${MANIFEST}`)
