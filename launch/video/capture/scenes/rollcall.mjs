// Roll call and the turn: one real human action in each of three beats (mail, a
// calendar block, three boards), and the two stills the turn needs
// (Mail before and after the assistant is opened beside it). Monday morning,
// 7 Dec 2026, in Lisbon, in the Dusk theme, staged by rollcall-stage.mjs.
//
//   node capture/scenes/rollcall.mjs              everything
//   node capture/scenes/rollcall.mjs mail life    just those (SCENES, at the end)
//
// Every window but Health's is 1280x800 at 2x: smaller than the app's own default, so that
// its words are read in the film. Every rect the scenes aim at is in the
// sidecar, measured on the page as it was filmed.
//
// Writes public/shots/roll-*/ and public/shots/rollcall.manifest.json
// (entries for the scenes run are replaced; the rest are kept).

import { existsSync, readFileSync, writeFileSync, mkdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { SHOTS, settle, shot, sequence, done } from '../lib.mjs'
import { openStaged, closeRoll } from './rollcall-stage.mjs'

const MANIFEST = join(SHOTS, 'rollcall.manifest.json')
const VIEW = { width: 1280, height: 800 }
// Smaller, so that the letter and the week's titles are larger on film.
const MAIL_VIEW = { width: 1100, height: 700 }
const CAL_VIEW = { width: 1040, height: 650 }
const entries = []
const caveats = []

function add(entry) {
  entries.push({ beat: '2. Roll call', ...entry })
}

/** A page of the roll call's Monday, in its window. */
const open = (opts) => openStaged({ day: 'monday', viewport: VIEW, ...opts })

// ── Motion helpers ───────────────────────────────────────────────────────

const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)
const lerp = (a, b, t) => a + (b - a) * t

/** Points from a to b over n steps, eased, with a slight arc like a hand. */
function glide(a, b, n, arc = 0.06) {
  const out = []
  const dx = b.x - a.x
  const dy = b.y - a.y
  for (let i = 1; i <= n; i++) {
    const t = ease(i / n)
    const bow = Math.sin(Math.PI * t) * arc
    out.push({ x: lerp(a.x, b.x, t) - dy * bow, y: lerp(a.y, b.y, t) + dx * bow })
  }
  return out
}

/** Per-step amounts that add up to `total`, eased in and out. */
function easedSteps(total, n) {
  const out = []
  let prev = 0
  for (let i = 1; i <= n; i++) {
    const v = total * ease(i / n)
    out.push(v - prev)
    prev = v
  }
  return out
}

/** Wait until the element's scrollTop stops moving (wheel scrolls can animate). */
async function scrollSettled(page, sel) {
  await page.evaluate(async (sel) => {
    const el = document.querySelector(sel)
    if (!el) return
    let last = -1
    for (let i = 0; i < 30; i++) {
      await new Promise((r) => requestAnimationFrame(() => r()))
      if (el.scrollTop === last) return
      last = el.scrollTop
    }
  }, sel)
}

async function box(page, sel) {
  const b = await page.locator(sel).first().boundingBox()
  if (!b) throw new Error(`no box for ${sel}`)
  return b
}
const center = (b, fx = 0.5, fy = 0.5) => ({ x: b.x + b.width * fx, y: b.y + b.height * fy })

function fresh(scene, name) {
  const dir = join(SHOTS, scene, name)
  if (existsSync(dir)) rmSync(dir, { recursive: true })
}

// ── roll-mail ────────────────────────────────────────────────────────────

async function rollMail() {
  const scene = 'roll-mail'
  const { page, errors, close } = await open({ section: 'mail', viewport: MAIL_VIEW, prefs: { 'jatayu.sidebar.folded': '["mail"]' } })
  const list = '.thread-rows'
  // The rows come some seconds after the page, and the painted card with them.
  await page.locator(`${list} [data-thread]`).nth(8).waitFor()
  await page.getByText('Mail at a glance').waitFor()
  await settle(page, 1500)
  const row = `[data-thread="${await page.evaluate(() => globalThis.__filmOpenThread)}"]`
  // The list stands where Marta's thread is half way down it, on a whole row.
  await page.locator(row).evaluate((el) => el.scrollIntoView({ block: 'center' }))
  await settle(page, 600)

  // The pointer goes to Marta's note about the sketches and opens it.
  fresh(scene, 'open')
  const rb = await box(page, row)
  const to = center(rb, 0.4, 0.55)
  let cur = { x: to.x + 190, y: to.y + 150 }
  const path = glide(cur, to, 20)
  const N = 40
  await page.mouse.move(cur.x, cur.y)
  await sequence(
    page,
    scene,
    'open',
    N,
    async (i) => {
      if (i >= 4 && i < 24) {
        cur = path[i - 4]
        await page.mouse.move(cur.x, cur.y)
      } else if (i === 28) {
        await page.mouse.down()
        return { cursor: { ...cur, down: true } }
      } else if (i === 29) {
        await page.mouse.up()
        await page.waitForSelector('article.message.open', { timeout: 5000 })
        await settle(page, 500)
      }
      return { cursor: { ...cur, down: false } }
    },
    {
      marks: { list, row, thread: '[data-mail-pane] article.message.open', subject: '[data-mail-pane] h1', pane: '[data-mail-pane]:has(article.message)' },
      note: '4-23 the pointer travels to "A first look at chapter four"; 28 press, 29 release (click), 30+ the thread is open.',
    },
  )
  await page.mouse.move(MAIL_VIEW.width - 40, MAIL_VIEW.height - 40)
  await settle(page, 400)
  await shot(page, scene, 'thread', {
    marks: { thread: '[data-mail-pane] article.message.open', subject: '[data-mail-pane] h1', list },
    note: 'The thread open: Marta Quintela (Tinta Press) on the first of the chapter four sketches.',
  })
  add({ scene, name: 'open', kind: 'sequence', frames: N, shows: 'The pointer opens Marta\u2019s "A first look at chapter four"', rects: ['list', 'row', 'thread', 'subject', 'pane'], notes: 'Press 28, release 29.' })
  add({ scene, name: 'thread', kind: 'still', shows: 'The open thread', rects: ['thread', 'subject', 'list'], notes: 'The turn\u2019s top window.' })
  if (errors.length) caveats.push(`roll-mail page errors: ${errors.join(' | ')}`)
  await close()
}

/** The turn's one window: Mail, then the same page with Ask pressed. */
async function rollRail() {
  const scene = 'roll-mail'
  const { page, errors, close } = await open({ section: 'mail', prefs: { 'jatayu.sidebar.folded': '["mail"]' } })
  await page.locator('.thread-rows [data-thread]').nth(8).waitFor()
  await page.getByText('Mail at a glance').waitFor()
  await settle(page, 1500)
  const row = `[data-thread="${await page.evaluate(() => globalThis.__filmOpenThread)}"]`
  await page.locator(row).evaluate((el) => el.scrollIntoView({ block: 'center' }))
  await page.locator(row).click()
  await page.waitForSelector('article.message.open', { timeout: 5000 })
  await page.mouse.move(980, 700)
  await settle(page, 1200)
  const ask = 'button[aria-label="Ask Jatayu about this"]'
  await shot(page, scene, 'ask-before', { marks: { ask, pane: '[data-mail-pane]:has(article.message)' }, note: 'The thread open, the assistant not yet.' })
  await page.locator(ask).click()
  const rail = 'aside[aria-label="Jatayu"]'
  await page.locator(rail).waitFor()
  await page.evaluate(async () => {
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    await agent.startThread()
    document.activeElement?.blur?.()
  })
  await page.getByText('Ask about anything in Jatayu').waitFor()
  await page.mouse.move(600, 740)
  // Not for long: the mock's long task soon speaks up and takes the panel.
  await settle(page, 1500)
  await shot(page, scene, 'rail', { marks: { rail, composer: `${rail} textarea` }, note: 'Ask pressed: the assistant beside the mail Sam is reading, nothing asked yet.' })
  add({ scene, name: 'ask-before', kind: 'still', shows: 'Mail with a thread open', rects: ['ask', 'pane'], notes: 'The turn.' })
  add({ scene, name: 'rail', kind: 'still', shows: 'The same with the assistant open beside it', rects: ['rail', 'composer'], notes: 'The turn.' })
  if (errors.length) caveats.push(`roll-mail (rail) page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-calendar ────────────────────────────────────────────────────────

/**
 * The week after the film's own (14-20 December), so that nothing on it can
 * clash with what Sunday's brief says of this one. Days are 1 (Monday the 14th)
 * to 7; times are decimal hours. No names that the film uses elsewhere.
 */
const EVENTS = [
  [1, 9, 1.5, 'Call with the printer', 0],
  [1, 12.5, 1, 'Lunch with Rui', 1],
  [2, 9.5, 2, 'Life drawing', 1],
  [3, 14, 1, 'Paper order', 0],
  [4, 10, 1.5, 'Framing for the fair', 0],
  [4, 16, 1.5, 'Ink wash class', 1],
  [5, 12.5, 1.5, 'Studio lunch', 1],
  [6, 9, 4, 'Market stall', 1],
  [7, 11, 2, 'Long walk', 1],
]
/** Time set aside, shown as blocks beside the meetings. */
const BLOCKS = [
  [1, 14, 1, 'Post prints'],
  [2, 13, 2.5, 'Colour tests'],
  [3, 15.5, 1.5, 'Scan pages'],
  [4, 13, 2.5, 'Thumbnails'],
  [5, 9, 2.5, 'Fair prints'],
  [5, 15, 1.5, 'Invoices'],
]
/** The block that is dragged, from Monday afternoon to Wednesday morning. */
const DRAGGED = 'Inking page 9'

async function rollCalendar() {
  const scene = 'roll-calendar'
  const { page, errors, close } = await open({
    section: 'calendar',
    viewport: CAL_VIEW,
    prefs: { 'jatayu.sidebar.folded': '["calendar"]' },
  })
  await settle(page, 800)
  await page.evaluate(async ({ events, blocks, dragged }) => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
    const range = { from: '2026-12-14', to: '2026-12-20' }
    for (const e of await api.events(range)) await api.deleteEvent(e.id, 'all').catch(() => {})
    for (const t of await api.tasks({ dueFrom: range.from, dueTo: range.to, limit: 500 })) await api.deleteTask(t.id)
    for (const b of await api.blocks(range)) await api.deleteBlock(b.id)
    const day = (d) => `2026-12-${13 + d}`
    const iso = (d, h) => `${day(d)}T${String(Math.floor(h)).padStart(2, '0')}:${String((h % 1) * 60).padStart(2, '0')}:00Z`
    const ids = ['c-google-work', 'c-google-family']
    const known = (await api.calendars()).map((c) => c.id)
    for (const [d, at, hours, title, cal] of events)
      await api.createEvent(known.includes(ids[cal]) ? ids[cal] : ids[0], { title, location: '', description: '', allDay: false, tz: 'Europe/Lisbon', recurrence: null, attendees: [], start: iso(d, at), end: iso(d, at + hours) })
    const book = (subject, title, d, at, hours) => calendar.book({ subject, title, day: day(d), startMinutes: at * 60, minutes: hours * 60, select: false })
    await calendar.refresh()
    for (const [d, at, hours, title] of blocks) await book({ type: 'adhoc' }, title, d, at, hours)
    const task = await api.newTask({ projectId: null, parentId: null, status: null })
    Object.assign(task, { title: dragged })
    await api.saveTask(task)
    await book({ type: 'task', id: task.id }, dragged, 1, 15.5, 1.5)
    await calendar.refresh()
  }, { events: EVENTS, blocks: BLOCKS, dragged: DRAGGED })
  await page.evaluate(async () => (await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')).calendar.goto('2026-12-14'))
  await settle(page, 1200)
  const blockSel = `.slot.movable:has-text("${DRAGGED}")`
  await page.locator(blockSel).first().waitFor({ timeout: 5000 })
  const marks = { grid: '.cal .pane', block: blockSel }
  // The grid from a quarter to nine, so that the whole working day is on it.
  await page.evaluate(() => {
    const col = document.querySelector('.col')
    let el = col
    while (el && !(el.scrollHeight > el.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(el).overflowY))) el = el.parentElement
    if (!el) throw new Error('the grid does not scroll')
    el.scrollTop += col.getBoundingClientRect().top + (col.getBoundingClientRect().height / 24) * 8.75 - el.getBoundingClientRect().top
  })
  const park = { x: CAL_VIEW.width - 20, y: CAL_VIEW.height - 10 }
  await page.mouse.move(park.x, park.y)
  await settle(page, 500)
  // Real mouse events, from Monday 15:30 to Wednesday 09:30.
  fresh(scene, 'drag')
  const bb = await box(page, blockSel)
  const cols = await page.evaluate(() => [...document.querySelectorAll('.col')].map((c) => { const r = c.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }))
  const grab = { x: bb.x + bb.width * 0.5, y: bb.y + 14 }
  const hourPx = bb.height / 1.5
  const wed = cols[2]
  const target = { x: wed.x + wed.w * 0.5, y: grab.y - hourPx * 6 }
  let cur = { x: grab.x + 70, y: grab.y + 60 }
  const approach = glide(cur, grab, 12)
  const carry = glide(grab, target, 30, 0.04)
  const N = 52
  await page.mouse.move(cur.x, cur.y)
  await sequence(
    page,
    scene,
    'drag',
    N,
    async (i) => {
      if (i < 2) return { cursor: { ...cur, down: false } }
      if (i < 14) {
        cur = approach[i - 2]
        await page.mouse.move(cur.x, cur.y)
        return { cursor: { ...cur, down: false } }
      }
      if (i < 16) {
        if (i === 14) await page.mouse.down()
        return { cursor: { ...cur, down: true } }
      }
      if (i < 46) {
        cur = carry[i - 16]
        await page.mouse.move(cur.x, cur.y, { steps: 2 })
        return { cursor: { ...cur, down: true } }
      }
      if (i === 46) {
        await page.mouse.up()
        await page.waitForTimeout(400)
      }
      return { cursor: { ...cur, down: false } }
    },
    { marks, note: 'Frames 2-13 the pointer reaches the block; 14 press; 16-45 drag from Mon 15:30 to Wed 09:30; 46 release.' },
  )
  await page.mouse.move(park.x, park.y)
  await settle(page, 600)
  await shot(page, scene, 'moved', { marks, note: 'After the drag: the inking block on Wednesday morning.' })
  add({ scene, name: 'drag', kind: 'sequence', frames: N, shows: `The "${DRAGGED}" block is dragged from Monday afternoon to Wednesday morning`, rects: ['grid', 'block'], notes: 'The week of 14-20 December. Press 14, release 46.' })
  add({ scene, name: 'moved', kind: 'still', shows: 'The week after the move', rects: ['grid', 'block'], notes: '' })
  if (errors.length) caveats.push(`roll-calendar page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-life ────────────────────────────────────────────────────────────

/** One app's board as it opens, on its painted card. */
async function board({ section, name, marks, ready, act, note, shows, notes = '', viewport, day, stage }) {
  const scene = 'roll-life'
  const { page, errors, close } = await open({ section, stage, ...(viewport ? { viewport } : {}), ...(day ? { day } : {}) })
  await page.locator(ready).first().waitFor()
  await settle(page, 900)
  if (act) await act(page)
  await page.mouse.move(600, 740)
  // The charts draw themselves in.
  await settle(page, 1800)
  await shot(page, scene, name, { marks, note })
  add({ scene, name, kind: 'still', shows, rects: Object.keys(marks), notes })
  if (errors.length) caveats.push(`roll-life (${name}) page errors: ${errors.join(' | ')}`)
  await close()
}

/** A card of the board, by its title. */
const card = (title) => `.board .slot:has-text("${title}")`

async function rollLife() {
  await health()
  await money()
  await screentime()
}

const health = () =>
  board({
    section: 'health',
    name: 'health',
    // Wide enough for the card to stand in one row.
    viewport: { width: 1440, height: 900 },
    // Monday evening, so that the card has a day in it: steps, meals, a mood.
    day: '2026-12-07T20:30:00Z',
    stage: { evening: true },
    ready: 'text=Health at a glance',
    // `more` is the first column of the card the film leaves out.
    marks: { pane: '.shell-stage', glance: card('Health at a glance'), more: `${card('Health at a glance')} >> text="Medications"` },
    note: 'Health, Overview, Monday 20:30: the day at a glance on its painted card, and the body.',
    shows: 'Health as it opens: last night, activity and mood at a glance, and the body below',
    notes: "No conditions, medicines or glucose: the mock persona's are emptied in the staged world.",
  })

const money = () =>
  board({
    section: 'money',
    name: 'money',
    // As narrow as makes the net worth card the shape it has on film, whole.
    viewport: { width: 1166, height: 800 },
    ready: 'text=This month in figures',
    // Net worth over 90 days, one of the card's own choices: over its usual
    // year "since 8 Dec" reads as a day that has not come.
    act: async (page) => {
      await page.evaluate(async () => {
        const { moneyBoard } = await window.__jl.mod('/src/lib/boards/board.svelte.ts')
        const card = moneyBoard.widgets.find((w) => w.type === 'moneyNetWorth')
        moneyBoard.rewindow(card.id, 90)
      })
      await page.getByText(/since \d+ Sept?/).waitFor()
    },
    marks: { pane: '.shell-stage', figures: card('This month in figures'), worth: card('Net worth') + ':not(:has-text("This month in figures"))' },
    note: 'Money, Overview, December 2026: the month in figures and the painted net worth. Euros; every bank and shop is made up.',
    shows: 'Money as it opens: the month in figures, and net worth over a year on its painted card',
  })

/** Last week: the week the Sunday brief says ran high. */
const screentime = () =>
  board({
    section: 'screentime',
    name: 'screentime',
    ready: 'text=Screen time at a glance',
    act: async (page) => {
      await page.locator('[data-view="week"]').first().click()
      await settle(page, 600)
      await page.getByRole('button', { name: 'Previous', exact: true }).first().click()
      await settle(page, 600)
    },
    marks: { pane: '.shell-stage', glance: card('Screen time at a glance') },
    note: "Screen time, Summary, last week (30 Nov to 6 Dec), all devices: an illustrator's apps and sites, all made up.",
    shows: 'Screen time as it opens, last week: the painted card, the days, the categories, the top apps and sites',
  })

// ── Runner ───────────────────────────────────────────────────────────────

const SCENES = {
  mail: rollMail,
  rail: rollRail,
  calendar: rollCalendar,
  life: rollLife,
  // one board of roll-life by itself
  health,
  money,
  screentime,
}

const want = process.argv.slice(2)
const run = want.length ? want : ['mail', 'rail', 'calendar', 'life']
for (const name of run) {
  const t0 = Date.now()
  try {
    await SCENES[name]()
    console.log(`${name}: ${Math.round((Date.now() - t0) / 1000)} s`)
  } catch (e) {
    console.error(`${name} failed:`, e)
    caveats.push(`${name} failed: ${e.message}`)
  }
}
await closeRoll()
await done()

// Merge into the manifest: replace what this run made, and drop what no longer is.
const made = new Set(entries.map((e) => `${e.scene}/${e.name}`))
const old = existsSync(MANIFEST) ? JSON.parse(readFileSync(MANIFEST, 'utf8')) : []
const there = (e) => existsSync(join(SHOTS, e.scene, e.kind === 'still' ? `${e.name}.png` : `${e.name}/index.json`))
const merged = [...old.filter((e) => !made.has(`${e.scene}/${e.name}`) && there(e)), ...entries]
const order = ['roll-mail', 'roll-calendar', 'roll-life']
merged.sort((a, b) => order.indexOf(a.scene) - order.indexOf(b.scene))
mkdirSync(SHOTS, { recursive: true })
writeFileSync(MANIFEST, JSON.stringify(merged, null, 2))
if (caveats.length) console.log('caveats:\n' + caveats.join('\n'))
