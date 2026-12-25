// The opening group: Saturday's Home with the morning brief read aloud,
// Sunday's weekly brief opened in its card, and "Keep Wednesday evening for
// Vera" landing on the calendar.
//
//   cd launch/video && PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH \
//     node capture/scenes/opening.mjs [open | tall] [sunday | brief | keepfree]
//
// Writes public/shots/open/*, public/shots/sunday/* and
// public/shots/opening.manifest.json: what the film uses and nothing else.
// See ../SHOTS.md.

import { existsSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { installHelpers, settle, shot, sequence, done, writeJson, SHOTS } from '../lib.mjs'
import {
  SATURDAY_EVENTS,
  SATURDAY_TASKS,
  WEEK_EVENTS,
  WEEK_TASKS,
  FAMILY,
  VERA_TASK,
  VERA_BLOCK,
  saturdayBrief,
  LISBON_SATURDAY,
  LISBON_SUNDAY,
  sundayBrief,
} from './opening-data.mjs'
import {
  prefsInit,
  layoutPrefs,
  stage,
  refreshStores,
  haveRecoveryCode,
  phrase,
  openFast,
  doneFast,
} from './opening-stage.mjs'
import { eagletReady, holdAnimations, holdClock, tick } from './media-stage.mjs'

const only = new Set(process.argv.slice(2))
const want = (s) => only.size === 0 || only.has(s)
const manifest = []

/**
 * Log an asset, and refuse one whose sidecar lost a rect: the film frames by
 * them, and a selector that stopped matching writes null without a word.
 */
function add(entry) {
  const base = join(SHOTS, entry.scene, entry.name)
  const { rects } = JSON.parse(readFileSync(entry.kind === 'sequence' ? join(base, 'index.json') : `${base}.json`, 'utf8'))
  const lost = Object.entries(rects)
    .filter(([, r]) => !r)
    .map(([name]) => name)
  if (lost.length) throw new Error(`${entry.scene}/${entry.name}: no rect for ${lost.join(', ')}`)
  manifest.push({ ...entry, rects: Object.keys(rects) })
  console.log(`  ${entry.scene}/${entry.name} (${entry.kind}${entry.frames ? `, ${entry.frames} frames` : ''})`)
}

async function go(page, section) {
  await page.evaluate(async (s) => {
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    await app.setSection(s)
  }, section)
  await settle(page, 900)
}

/**
 * Press Listen, as a person does: the button turns to Stop and the player
 * comes up in the app bar.
 */
async function listenTo(page, buttons) {
  await page.locator(`${buttons} button`, { hasText: 'Listen' }).click()
  const { width, height } = page.viewportSize()
  await page.mouse.move(width / 2, height - 4)
  await page.locator(`${buttons} button`, { hasText: 'Stop' }).waitFor()
  await stillReading(page)
}

/** The mock reads a few short sentences and ends: back to the first of them. */
async function stillReading(page) {
  await page.evaluate(async () => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    await api.listenSkip(-99)
  })
  await page.locator('.player[aria-label="Reading aloud"]').waitFor()
  await page.waitForTimeout(400)
}

/**
 * Home as Sam arranged it: the brief across the top, today in three cards, and
 * last night's sleep under them, running on below the window as a page does.
 */
const HOME = layoutPrefs([
  ['brief', 'large'],
  ['todayEvents', 'small'],
  ['todayTasks', 'small'],
  ['weather', 'small'],
  ['healthSleep', 'large'],
])

// ── Saturday: Home, the brief on top, being read aloud ────────────────────

async function saturday(name, win) {
  const { page, errors, close } = await openFast({
    day: 'saturday',
    section: 'journal',
    viewport: { width: win.width, height: win.height },
    dpr: win.dpr,
    init: prefsInit({ ...HOME, 'jatayu:assistant-open': '0', 'jatayu.sidebar.folded': '[]' }),
  })
  await installHelpers(page)
  await stage(page, {
    events: SATURDAY_EVENTS,
    tasks: SATURDAY_TASKS,
    briefs: [{ id: 'run-film-sat', routineId: 'ro-brief', at: '2026-12-05T07:00:00Z', brief: saturdayBrief() }],
    glance: {
      nextEvent: {
        id: 'sat-lunch',
        title: 'Lunch with Rui',
        start: SATURDAY_EVENTS[0].start,
        end: SATURDAY_EVENTS[0].end,
        day: '2026-12-05',
        allDay: false,
        color: '#9333ea',
      },
      tasksToday: 1,
      unreadMail: 3,
    },
    weather: LISBON_SATURDAY,
  })
  await haveRecoveryCode(page)
  await refreshStores(page)
  await go(page, 'overview')
  // Every card has read what it shows: a loaded machine takes its time.
  for (const words of ['Lunch with Rui', 'Finish the chapter four sketches', 'Clear sky', 'asleep'])
    await page.locator('.slot:not(:has(.brief))', { hasText: words }).first().waitFor()
  await settle(page, 1200)

  await listenTo(page, '.brief-actions')
  await shot(page, 'open', name, {
    marks: {
      briefCard: '.slot:has(.brief)',
      eyebrow: '.brief-eyebrow',
      headline: '.brief-headline',
      // The sentence itself: the column it is set in is wider than its lines.
      headlineText: await phrase(page, '.brief-headline', 'Your morning’s clear until one — a good time to finish the chapter four sketches.'),
      stats: '.brief .stats',
      read: '.brief-actions .btn-primary',
      listen: '.brief-actions .btn-outline',
      player: '.player[aria-label="Reading aloud"]',
    },
    note: 'Saturday 08:10, Home, the morning brief being read aloud',
  })
  rescale('open', name, 'still', win.dpr)
  add({
    scene: 'open',
    name,
    kind: 'still',
    shows:
      'Home on Saturday 5 December, 08:10: the painted Brief card across the top, "Morning brief · Saturday 5 December", "Your morning’s clear until one — a good time to finish the chapter four sketches.", its figures, the day\'s line, Read and Stop (Listen has been pressed); the reading player in the app bar; Today\'s events, Tasks for today and Weather under it, and the top of Last night',
    beat: '1. Open: the morning brief',
    notes: 'The player shows only the title; the voice is dubbed in the film.',
  })

  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

// ── Sunday: the weekly brief, then "Keep Wednesday evening for Vera" ───────

/** The hours of the week grid that show, from `fromHour` down. */
async function scrollGrid(page, fromHour) {
  await page.evaluate((h) => {
    const body = document.querySelector('.grid .body.scroll')
    const hour = document.querySelector('.grid .hour')
    if (!body || !hour) throw new Error('no week grid')
    body.scrollTop = h * hour.getBoundingClientRect().height
  }, fromHour)
  await page.waitForTimeout(250)
}

/** Sunday's records, written into a freshly opened page. Returns their ids. */
async function stageSunday(page) {
  await installHelpers(page)
  const ids = await stage(page, {
    events: WEEK_EVENTS,
    // The bike practice is a real task under the mock's own goal "Vera rides
    // without stabilisers", undated and with no time set aside: the calendar's
    // To schedule list carries it until the block takes it.
    tasks: [...WEEK_TASKS, VERA_TASK],
    areas: [FAMILY],
    briefs: [
      { id: 'run-film-weekly', routineId: 'ro-brief-weekly', at: '2026-12-06T08:00:00Z', brief: sundayBrief() },
      { id: 'run-film-sat', routineId: 'ro-brief', at: '2026-12-05T07:00:00Z', brief: saturdayBrief() },
    ],
    glance: {
      nextEvent: {
        id: 'mon-cover',
        title: 'Cover review',
        start: WEEK_EVENTS[0].start,
        end: WEEK_EVENTS[0].end,
        day: '2026-12-07',
        allDay: false,
        color: '#c2410c',
      },
      tasksToday: 0,
      unreadMail: 2,
    },
    weather: LISBON_SUNDAY,
  })
  await haveRecoveryCode(page)
  await refreshStores(page)
  return ids
}

const SUNDAY_PREFS = {
  ...HOME,
  'jatayu:assistant-open': '0',
  'jatayu.calendar.view': 'week',
  'jatayu.sidebar.folded': JSON.stringify(['calendar']),
}

// The calendar beat's window: 2048x1152 CSS px at 1.875x, so its frames are
// 3840x2160. At 1920x1080 the Wednesday column, with the rail and the To
// schedule list both open, cut the block's title. The rail is 400 px wide -- a
// real setting, the width it is dragged to, remembered -- so the tool card's
// one line does not break its date.
const CAL = { width: 2048, height: 1152, dpr: 1.875, rail: 400 }

// The weekly brief's window, 16:9 as well: the scene shows it in a frame of
// that shape, and at 900 high the bar down the side has room for every app.
const WIDE = { width: 1600, height: 900, dpr: 2.4 }

/**
 * lib's shot/sequence write width, height and rects at its fixed 2x; these
 * windows have a scale of their own, so the JSON is rescaled to the image it
 * sits beside.
 */
function rescale(scene, name, kind, dpr) {
  const file = kind === 'sequence' ? join(SHOTS, scene, name, 'index.json') : join(SHOTS, scene, `${name}.json`)
  const meta = JSON.parse(readFileSync(file, 'utf8'))
  const k = dpr / meta.dpr
  const scale = (r) => (r ? { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k } : r)
  meta.width = Math.round(meta.width * k)
  meta.height = Math.round(meta.height * k)
  meta.dpr = dpr
  meta.rects = Object.fromEntries(Object.entries(meta.rects).map(([n, r]) => [n, scale(r)]))
  if (meta.cursor) meta.cursor = meta.cursor.map((c) => ({ ...c, x: c.x * k, y: c.y * k }))
  writeJson(file, meta)
}

async function weeklyBrief() {
  const { page, errors, close } = await openFast({
    day: 'sunday',
    section: 'journal',
    viewport: { width: WIDE.width, height: WIDE.height },
    dpr: WIDE.dpr,
    init: prefsInit(SUNDAY_PREFS),
  })
  await stageSunday(page)
  await go(page, 'overview')
  // Read: the brief opens inside its card.
  await page.evaluate(async () => {
    const { overview } = await window.__jl.mod('/src/lib/overview/overview.svelte.ts')
    await overview.openBrief()
  })
  await page.locator('.brief-full article.page').waitFor()
  await settle(page, 1500)
  await listenTo(page, '.brief-full .tools')

  // Every line the voice reads, by its words.
  const article = '.brief-full article.page'
  const marks = async () => ({
    briefCard: '.slot:has(.brief)',
    article,
    kicker: `${article} .kicker`,
    player: '.player[aria-label="Reading aloud"]',
    headline: await phrase(page, `${article} .headline`, 'Four meetings this week, and Thursday’s the big one: Studio plans with Ana at 11.'),
    big: await phrase(page, `${article} .headline`, 'Thursday’s the big one'),
    weekPart: `${article} section.part:has(h2:has-text("The week ahead"))`,
    thursday: await phrase(page, `${article} .prose li`, 'Thursday is the full day: Studio plans with Ana at 11, then the picture-book pitch at 3.'),
    veraLine: await phrase(page, `${article} .prose p`, 'Wednesday evening is free: a good time for bike practice with Vera.'),
    vera: await phrase(page, `${article} .prose p`, 'Wednesday evening is free: a good time for bike practice with Vera. Nothing is set aside for it yet; I can keep the evening for you.'),
    insurance: await phrase(page, `${article} .prose p`, 'Your car insurance is due on Thursday, and no time is set aside for it.'),
    goalsPart: `${article} section.part:has(h2:has-text("Goals this week"))`,
    goalVera: await phrase(page, `${article} .prose li`, 'Vera rides without stabilisers: no practice for nine days, and none set aside this week.'),
  })
  await shot(page, 'sunday', 'brief', { marks: await marks(), note: 'Sunday 08:40, Home, the weekly brief opened in its card' })
  rescale('sunday', 'brief', 'still', WIDE.dpr)
  add({
    scene: 'sunday',
    name: 'brief',
    kind: 'still',
    shows:
      'Home on Sunday 6 December, 08:40, the weekly brief opened in its card and being read aloud (Stop, the player in the app bar): "Four meetings this week, and Thursday’s the big one: Studio plans with Ana at 11." and The week ahead, a line a day, with the Vera sentence and the car insurance under it',
    beat: '4. Sunday -- the weekly brief',
    notes: 'A 1600x900 window at 2.4x (3840x2160). goalVera and goalsPart are below the fold here: brief-tall has them.',
  })

  // The whole page, for the camera to go down it. The window is made as tall
  // as what it scrolls, so nothing on the page moves.
  const hidden = await page.evaluate(() => {
    let most = 0
    for (const el of document.querySelectorAll('.overview, .overview *, main, main *')) {
      const over = el.scrollHeight - el.clientHeight
      if (over > most && /auto|scroll/.test(getComputedStyle(el).overflowY)) most = over
    }
    return most
  })
  if (!hidden) throw new Error('the open brief does not scroll: nothing to make a tall shot of')
  await page.setViewportSize({ width: WIDE.width, height: WIDE.height + hidden })
  await settle(page, 800)
  await stillReading(page)
  await shot(page, 'sunday', 'brief-tall', { marks: await marks(), note: 'The same page whole, for a pan' })
  rescale('sunday', 'brief-tall', 'still', WIDE.dpr)
  add({
    scene: 'sunday',
    name: 'brief-tall',
    kind: 'still',
    shows:
      'The same page at its full height: the headline, The week ahead with the Vera sentence and the insurance, Goals this week (Vera rides without stabilisers: no practice for nine days, and none set aside this week), Who you’ll see, The week’s weather',
    beat: '4. Sunday -- the weekly brief',
    notes: '1600 CSS px wide at 2.4x, as tall as the page: pan or crop. The same render as brief.png at the top.',
  })
  const at = (name) => JSON.parse(readFileSync(join(SHOTS, 'sunday', `${name}.json`), 'utf8')).rects.headline
  const [a, b] = [at('brief'), at('brief-tall')]
  if (Math.abs(a.x - b.x) + Math.abs(a.y - b.y) > 1) throw new Error('brief and brief-tall do not line up')

  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

/** "Keep Wednesday evening for Vera.", said with the week beside it. */
async function keepFree() {
  const { page, errors, close } = await openFast({
    day: 'sunday',
    section: 'journal',
    viewport: { width: CAL.width, height: CAL.height },
    dpr: CAL.dpr,
    init: prefsInit({ ...SUNDAY_PREFS, 'jatayu:assistant-width': String(CAL.rail) }),
    bird: true,
  })
  const ids = await stageSunday(page)
  await go(page, 'calendar')
  await page.evaluate(async () => {
    const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
    calendar.selection = null
    if (calendar.view !== 'week') calendar.setView('week')
    calendar.goto('2026-12-09')
    await calendar.refresh()
  })
  await settle(page, 900)
  const FROM = 8.6
  await scrollGrid(page, FROM)

  // Where Wednesday 17:30-19:00 is on the grid, block or no block.
  const evening = () =>
    page.evaluate(() => {
      const col = document.querySelectorAll('.grid .canvas .col')[2]
      const canvas = document.querySelector('.grid .canvas')
      const hour = document.querySelector('.grid .hour')?.getBoundingClientRect().height
      if (!col || !canvas || !hour) throw new Error('no Wednesday on the grid')
      const c = col.getBoundingClientRect()
      return { x: c.x, y: canvas.getBoundingClientRect().top + 17.5 * hour, w: c.width, h: 1.5 * hour }
    })
  // (No mark for the block, which is not there yet: a selector that matches
  // nothing is waited for until the page's own timeout, two minutes.)
  const calMarks = async () => ({
    grid: '.grid',
    thursday: '.slot.event[title^="Studio plans"]',
    wednesdayEvening: await evening(),
    // The task in the To schedule list: there before, gone once the block takes
    // it (the calendar drops a task with time booked in view).
    toSchedule: 'button.todo:has(.tname:text-is("Bike practice with Vera"))',
  })

  // The rail, in voice mode. A real mock voice session is started, its
  // built-in exchange is let run and removed, then the film's turn is played
  // through the session's own event path.
  await page.evaluate(async () => {
    const mod = window.__jl.mod
    const { agent } = await mod('/src/lib/assistant/agent.svelte.ts')
    const { voice } = await mod('/src/lib/voice/voice.svelte.ts')
    if (!agent.open) await agent.toggle()
    await agent.startThread()
    await voice.start()
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
    for (let k = 0; ; k++) {
      if (agent.turns.length >= 2 && voice.state === 'listening' && !agent.busy) break
      if (k > 120) throw new Error('the mock voice session never got back to listening')
      await sleep(100)
    }
    agent.turns.splice(0, agent.turns.length)
  })
  await settle(page, 900)
  await scrollGrid(page, FROM)
  // The block, saved but not among the film's yet, so the calendar does not have
  // it: `landBlock` lets it, and asks the calendar to look again.
  await page.evaluate(
    async ({ b, taskId }) => {
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const block = await api.newBlock({ subject: { type: 'task', id: taskId }, start: b.start, minutes: b.minutes, kind: 'planned' })
      await api.saveBlock(block)
      window.__film.landing = block.id
    },
    { b: VERA_BLOCK, taskId: ids[VERA_TASK.key] },
  )
  await eagletReady(page)
  if (!(await page.locator('aside[aria-label="Jatayu"] canvas').count())) throw new Error('no eaglet over the rail')
  // From here on the time is the film's: the page's clock (the eaglet's, the
  // seconds beside "Thinking") and its animations move a frame at a time.
  await holdClock(page)
  await holdAnimations(page)
  await page.clock.runFor(34)

  await shot(page, 'sunday', 'keep-free-before', { marks: await calMarks(), note: 'The week of 7-13 December and the rail listening, before Sam speaks' })
  rescale('sunday', 'keep-free-before', 'still', CAL.dpr)
  add({
    scene: 'sunday',
    name: 'keep-free-before',
    kind: 'still',
    shows:
      'Calendar, the week of 7-13 December, seen on Sunday: Monday 11:00 Cover review, Wednesday 14:00 Print proofs, Thursday 11:00 Studio plans and 15:00 Picture-book pitch; Wednesday evening empty; To schedule holds Send the cover roughs to Marta, Pay the car insurance, Invoice Tinta Press for chapter four and Bike practice with Vera; the Jatayu rail beside it in voice mode, Listening',
    beat: '4. Sunday -- "Keep Wednesday evening for Vera"',
    notes:
      'The same window as keep-free-voice (2048x1152 at 1.875x, 3840x2160) before its first frame. wednesdayEvening is where the block lands; toSchedule is the task\'s row, which leaves the list when it does.',
  })

  const ask = 'Keep Wednesday evening for Vera.'
  const reply = 'Done — Wednesday from half past five is Vera’s.'
  const words = ['Done — ', 'Wednesday ', 'from ', 'half past ', 'five ', 'is ', 'Vera’s.']
  if (words.join('') !== reply) throw new Error('the pieces do not make the reply')

  // The real create_time_block call for it: the task's id, so the block is the
  // task's time and called by its name, and the summary the tool writes.
  const call = { callId: 'film-call-block', name: 'create_time_block' }
  const args = {
    date: VERA_BLOCK.date,
    start_time: VERA_BLOCK.startTime,
    end_time: VERA_BLOCK.endTime,
    task_id: ids[VERA_TASK.key],
  }
  const summary = `created time block ${VERA_BLOCK.name} on ${VERA_BLOCK.date}`
  const landBlock = () =>
    page.evaluate(async () => {
      const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
      window.__film.blocks.add(window.__film.landing)
      // (Not waited for: the mock answers after 40 ms, and its clock is ours.)
      void calendar.refresh()
    })
  const landed = () => page.locator('.slot.block[title^="Bike practice with Vera"]').count()

  // The scene's own time, a frame for every film frame from the cut to the
  // calendar until the camera has left the rail (scenes/Sunday.tsx reads these
  // from the sidecar): Listening, Sam speaking, "Working it out", the turn, the
  // tool, the block, the reply.
  const V = { hearing: 36, understanding: 90, heard: 94, preparing: 100, started: 105, finished: 113, speaking: 117, words: 119, perWord: 2 }
  const end = V.words + words.length * V.perWord
  const frames = end + 19
  const emit = (ev) =>
    page.evaluate(async (ev) => {
      const { mockVoiceEmit, mockVoiceRunning } = await window.__jl.mod('/src/lib/mock/mock-voice.ts')
      if (!mockVoiceRunning()) throw new Error('the voice session has ended')
      mockVoiceEmit(ev)
    }, ev)
  const agentEvent = (event) => emit({ type: 'agent', event })
  const step = (i) => Math.round(((i + 1) * 1000) / 30) - Math.round((i * 1000) / 30)

  rmSync(join(SHOTS, 'sunday', 'keep-free-voice'), { recursive: true, force: true })
  await sequence(
    page,
    'sunday',
    'keep-free-voice',
    frames,
    async (i) => {
      if (i === V.hearing) await emit({ type: 'state', state: 'hearing' })
      if (i === V.understanding) await emit({ type: 'state', state: 'understanding' })
      if (i === V.heard) {
        await emit({ type: 'heard', text: ask })
        await emit({ type: 'state', state: 'thinking' })
        await agentEvent({ type: 'started', messageId: 'film-keep-free' })
      }
      if (i === V.preparing) await agentEvent({ type: 'toolPreparing', ...call })
      if (i === V.started) await agentEvent({ type: 'toolStarted', ...call, arguments: args })
      if (i === V.finished - 1) await landBlock()
      if (i === V.finished) await agentEvent({ type: 'toolFinished', ...call, ok: true, summary, files: [] })
      if (i === V.speaking) await emit({ type: 'state', state: 'speaking' })
      if (i >= V.words && i < end && (i - V.words) % V.perWord === 0) await agentEvent({ type: 'delta', text: words[(i - V.words) / V.perWord] })
      if (i === end) await agentEvent({ type: 'finished', messageId: 'film-keep-free' })
      if (i === end + 6) await emit({ type: 'state', state: 'listening' })
      await page.clock.runFor(step(i))
      await tick(page, i === 0 ? 0 : step(i))
      if (i === V.finished - 1 && (await landed())) throw new Error('the block landed a frame early')
      if (i === V.finished && !(await landed())) throw new Error('the block has not landed')
    },
    {
      // Measured after the last frame, when the block is there.
      marks: {
        grid: '.grid',
        thursday: '.slot.event[title^="Studio plans"]',
        block: '.slot.block[title^="Bike practice with Vera"]',
        rail: 'aside.panel[aria-label="Jatayu"]',
        ask: 'article.turn.user .said',
        replyTurn: 'article.turn.assistant',
        reply: 'article.turn.assistant .reply',
        card: 'article.turn.assistant .steps',
        voiceBar: 'aside.panel .voice[aria-label="Talking to Jatayu"]',
      },
      note: 'Voice mode: Sam says it, the block lands, Jatayu answers aloud',
    },
  )
  rescale('sunday', 'keep-free-voice', 'sequence', CAL.dpr)
  const index = join(SHOTS, 'sunday', 'keep-free-voice', 'index.json')
  writeJson(index, { ...JSON.parse(readFileSync(index, 'utf8')), film: { hearing: V.hearing, understanding: V.understanding, heard: V.heard, block: V.finished } })
  add({
    scene: 'sunday',
    name: 'keep-free-voice',
    kind: 'sequence',
    frames,
    shows: `The week beside the rail in voice mode: the eaglet in its header, Listening (0-${V.hearing}), Sam speaking (${V.hearing}-${V.understanding}), "${ask}" as Sam's turn (${V.heard}), the create_time_block step, the Bike practice with Vera block on Wednesday 17:30-19:00 (${V.finished}) as the task leaves To schedule, Speaking (${V.speaking}) as "${reply}" streams in, then Listening`,
    beat: '4. Sunday -- "Keep Wednesday evening for Vera"',
    notes: `2048x1152 window at 1.875x (3840x2160 frames), 30 fps. Key frames: Sam speaks ${V.hearing}, turn ${V.heard}, block ${V.finished}, speaking ${V.speaking}, reply done ${end}, listening ${end + 6}.`,
  })

  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

// ── main ──────────────────────────────────────────────────────────────────

try {
  if (want('open')) await saturday('home-listen', { width: 1440, height: 900, dpr: 2 })
  // The 9:16 cut's: the same Home in a window as narrow as its frame, where
  // the words are half as large again and the page ends at a card's edge.
  if (want('open') || want('tall')) await saturday('home-listen-tall', { width: 960, height: 1070, dpr: 2.5 })
  if (want('sunday') || want('brief')) await weeklyBrief()
  if (want('sunday') || want('keepfree')) await keepFree()
} finally {
  await doneFast()
  await done()
}
// A partial run (`opening.mjs open`) keeps the other shots' entries.
const manifestPath = join(SHOTS, 'opening.manifest.json')
const made = new Set(manifest.map((m) => `${m.scene}/${m.name}`))
const kept = existsSync(manifestPath)
  ? JSON.parse(readFileSync(manifestPath, 'utf8')).filter((m) => !made.has(`${m.scene}/${m.name}`))
  : []
const order = ['open/home-listen', 'open/home-listen-tall', 'sunday/brief', 'sunday/brief-tall', 'sunday/keep-free-before', 'sunday/keep-free-voice']
const place = (m) => order.indexOf(`${m.scene}/${m.name}`)
writeJson(
  manifestPath,
  [...kept, ...manifest].filter((m) => place(m) >= 0).sort((a, b) => place(a) - place(b)),
)
