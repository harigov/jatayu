// Roll call (storyboard section 2): one real human action in each app, and a
// clean still of each app's best frame for the turn (section 3). Monday morning, 7 Dec 2026,
// in Lisbon, in the Dusk theme, with the world staged by rollcall-stage.mjs
// (Sam Weatherby's mail, calendar, files, feed, money and screen time; no
// real brands).
//
//   node capture/scenes/rollcall.mjs              every scene
//   node capture/scenes/rollcall.mjs mail files   just those
//   node capture/scenes/rollcall.mjs search       one shot of a scene (SCENES, at the end)
//
// Podcasts and Health are filmed on the phone (mobile.mjs); here they are the
// turn's stills. Every number the scenes aim a camera at is a rect in the
// sidecar, measured on the page as it was filmed.
//
// Writes public/shots/roll-*/ and public/shots/rollcall.manifest.json
// (entries for the scenes run are replaced; the rest are kept).

import { existsSync, readFileSync, writeFileSync, mkdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { SHOTS, settle, shot, sequence, done, browser } from '../lib.mjs'
import { openStaged, closeRoll, LANTERN, NEWSLETTER } from './rollcall-stage.mjs'
import { ROLL_BOOK_EDITS } from './media-book.mjs'
import { WEEK_EVENTS, WEEK_TASKS } from './opening-data.mjs'
import { lanternPng, loose, sketches, newsletterHtml } from './rollcall-art.mjs'

const MANIFEST = join(SHOTS, 'rollcall.manifest.json')
const entries = []
const caveats = []

function add(entry) {
  entries.push({ beat: '2. Roll call', ...entry })
}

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
  const { page, errors, close } = await openStaged({ day: 'monday', section: 'mail' })
  const list = '.thread-rows'
  // The rows come some seconds after the page, and the painted card with them.
  await page.locator(`${list} [data-thread]`).nth(8).waitFor()
  await page.getByText('Mail at a glance').waitFor()
  await settle(page, 1500)
  const threadId = await page.evaluate(() => globalThis.__filmOpenThread)
  const row = `[data-thread="${threadId}"]`
  const marks = { list, row }

  // Scroll a little, then open Marta's note about the sketches.
  fresh(scene, 'open')
  const lb = await box(page, list)
  let cur = { x: lb.x + lb.width * 0.62, y: lb.y + lb.height * 0.62 }
  const drift = glide({ x: cur.x + 40, y: cur.y + 30 }, cur, 8, 0)
  const wheel = easedSteps(240, 30)
  let path = []
  let downAt = -1
  const N = 72
  await page.mouse.move(drift[0].x, drift[0].y)
  await sequence(
    page,
    scene,
    'open',
    N,
    async (i) => {
      if (i < 8) {
        cur = drift[i]
        await page.mouse.move(cur.x, cur.y)
      } else if (i < 38) {
        await page.mouse.wheel(0, wheel[i - 8])
        await scrollSettled(page, list)
      } else if (i === 38) {
        const rb = await box(page, row)
        path = glide(cur, center(rb, 0.36, 0.52), 16)
      } else if (i > 38 && i <= 54) {
        cur = path[i - 39]
        await page.mouse.move(cur.x, cur.y)
      } else if (i === 56) {
        await page.mouse.down()
        downAt = i
        return { cursor: { ...cur, down: true } }
      } else if (i === 57) {
        await page.mouse.up()
        await page.waitForTimeout(250)
      } else if (i === 58) {
        await page.waitForSelector('article.message.open', { timeout: 5000 }).catch(() => {})
        await settle(page, 300)
      }
      return { cursor: { ...cur, down: false } }
    },
    {
      marks: { ...marks, thread: '[data-mail-pane] article.message.open', subject: '[data-mail-pane] h1', pane: '[data-mail-pane]:has(article.message)' },
      note: 'Frames 0-7 still; 8-37 the inbox scrolls 240 px by wheel; 39-54 the pointer travels to "A first look at chapter four"; 56 press, 57 release (click), 58+ the thread is open.',
    },
  )
  await page.mouse.move(1180, 860)
  // The list from its top for the still: a section heading, not a cut row.
  await page.evaluate(() => {
    const l = document.querySelector('.thread-rows')
    if (l) l.scrollTop = 0
  })
  await settle(page, 400)
  await shot(page, scene, 'thread', {
    marks: { thread: '[data-mail-pane] article.message.open', subject: '[data-mail-pane] h1', list },
    note: "The thread open: Marta Quintela (Tinta Press) on the first of the chapter four sketches. Pointer moved away (no hover).",
  })
  add({ scene, name: 'open', kind: 'sequence', frames: N, shows: 'The inbox scrolls gently, the pointer goes to Marta\'s "A first look at chapter four" and clicks; the thread opens beside the list', rects: [...Object.keys(marks), 'thread', 'subject', 'pane'], notes: 'Cursor track in index.json (press at frame 56, release 57). Draw a pointer in the film; headless has none.' })
  add({ scene, name: 'thread', kind: 'still', shows: 'Best frame: the open thread, a warm note from the editor about the harbour spread', rects: ['thread', 'subject', 'list'], notes: 'Push in on the message card.' })
  if (errors.length) caveats.push(`roll-mail page errors: ${errors.join(' | ')}`)
  await close()
}

/** The turn's one window: Mail as it opens, the assistant beside it with nothing asked yet. */
async function rollRail() {
  const scene = 'roll-mail'
  const { page, errors, close } = await openStaged({
    day: 'monday',
    section: 'mail',
    prefs: { 'jatayu:assistant-open': '1', 'jatayu.sidebar.folded': '["mail"]' },
  })
  await page.locator('.thread-rows [data-thread]').nth(8).waitFor()
  await page.getByText('Mail at a glance').waitFor()
  await page.evaluate(async () => {
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    await agent.startThread()
    document.activeElement?.blur?.()
  })
  const rail = 'aside[aria-label="Jatayu"]'
  await page.locator(`${rail} .empty .inner`).waitFor()
  await page.mouse.move(700, 893)
  // The eaglet first looks down at what Sam is doing; some ten seconds in it
  // looks up and waves. (Look at the picture: a loaded machine shifts it.)
  await settle(page, 10_500)
  const marks = { rail, empty: `${rail} .empty .inner`, lead: `${rail} .empty .blank-lead`, note: `${rail} .empty .blank-note`, composer: `${rail} textarea` }
  await shot(page, scene, 'rail', { marks, note: 'Mail as it opens on Monday morning, the assistant beside it, a new conversation with nothing asked yet.' })
  add({ scene, name: 'rail', kind: 'still', shows: 'Mail with the assistant open beside it: "Ask about anything in Jatayu", and what it can read and change', rects: Object.keys(marks), notes: 'The one window the turn (section 3) closes into.' })
  if (errors.length) caveats.push(`roll-mail (rail) page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-calendar ────────────────────────────────────────────────────────

/**
 * The time Sam has set aside by Monday morning, for the work the film is about:
 * the cover roughs, the pitch, chapter four. `task` is one of the week's own
 * (WEEK_TASKS); the rest are only a name. Nothing on Tuesday, which Sunday's
 * brief calls clear; nothing on Wednesday evening, nor for bike practice or the
 * car insurance, which it says have no time set aside; and nothing on Friday,
 * whose own brief (the Private scene) finds the day free until dinner: a brief
 * counts set-aside time as taken.
 */
const SET_ASIDE = [
  { task: 'roughs', title: 'Cover roughs', day: '2026-12-07', at: 9, minutes: 120 },
  { title: 'Colour tests', day: '2026-12-09', at: 15.5, minutes: 90 },
  { title: 'Lighthouse spread', day: '2026-12-10', at: 8.5, minutes: 120 },
  { title: 'Prepare the pitch', day: '2026-12-10', at: 13, minutes: 90 },
  { title: 'Morning run', day: '2026-12-12', at: 9, minutes: 60 },
  { title: 'Sketching outdoors', day: '2026-12-13', at: 10.5, minutes: 120 },
]

async function rollCalendar() {
  const scene = 'roll-calendar'
  const { page, errors, close } = await openStaged({
    day: 'monday',
    section: 'calendar',
    prefs: { 'jatayu.sidebar.folded': '["calendar"]' },
  })
  await settle(page, 800)
  // The week Sunday's brief describes, from the same lists -- Monday's cover
  // review is the stage's own -- with what is due on each day, and in place of
  // the mock's own week the time Sam has set aside; and the drawing time Sam
  // moves here: a task with a block of time.
  await page.evaluate(async ({ events, due, setAside }) => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
    for (const t of await api.tasks({ dueFrom: '2026-12-07', dueTo: '2026-12-13', limit: 500 })) await api.deleteTask(t.id)
    for (const b of await api.blocks({ from: '2026-12-07', to: '2026-12-13' })) await api.deleteBlock(b.id)
    for (const { key: _, calendarId, ...e } of events)
      await api.createEvent(calendarId, { description: '', allDay: false, tz: 'Europe/Lisbon', recurrence: null, ...e })
    const add = async ({ title, dueDate, priority, estimateMinutes }) => {
      const task = await api.newTask({ projectId: null, parentId: null, status: null })
      Object.assign(task, { title, dueDate, ...(priority ? { priority } : {}), ...(estimateMinutes ? { estimateMinutes } : {}) })
      await api.saveTask(task)
      return task.id
    }
    const ids = {}
    for (const t of due) ids[t.key] = await add(t)
    const spread = await add({ title: 'Harbour spread', dueDate: '2026-12-11' })
    window.__filmTask = spread
    await calendar.refresh()
    for (const { task, title, day, at, minutes } of setAside)
      await calendar.book({ subject: task ? { type: 'task', id: ids[task] } : { type: 'adhoc' }, title, day, startMinutes: at * 60, minutes, select: false })
    await calendar.book({ subject: { type: 'task', id: spread }, day: '2026-12-07', startMinutes: 15 * 60 + 30, minutes: 150, select: false })
    await calendar.refresh()
  }, { events: WEEK_EVENTS.filter((e) => e.key !== 'mon-cover'), due: WEEK_TASKS, setAside: SET_ASIDE })
  await settle(page, 800)
  // Sunday's brief must be true of what is on film.
  const week = await page.locator('.cal .pane').first().innerText()
  for (const said of ['Bike practice', 'Vera', 'Book the van', 'Easy run']) if (week.includes(said)) throw new Error(`"${said}" is on the week's calendar`)
  // By its words: a hovered block's title is lent to its tooltip.
  const blockSel = '.slot.movable:has-text("Harbour spread")'
  await page.locator(blockSel).first().waitFor({ timeout: 5000 })
  const marks = { grid: '.cal .pane', block: blockSel, side: '.cal .side' }
  // Selected first, so the pane beside the grid shows its times before the
  // drag and the drop is seen to change them.
  await page.locator(blockSel).first().click()
  await page.mouse.move(1300, 870)
  await settle(page, 500)
  // Drag the block from Monday 15:30 to Wednesday 09:30 with real mouse events.
  fresh(scene, 'drag')
  const bb = await box(page, blockSel)
  const cols = await page.evaluate(() => [...document.querySelectorAll('.col')].map((c) => { const r = c.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }))
  const grab = { x: bb.x + bb.width * 0.5, y: bb.y + 18 }
  // Hour height from the grid: the block is 150 min tall.
  const hourPx = bb.height / 2.5
  const wed = cols[2]
  const target = { x: wed.x + wed.w * 0.5, y: grab.y - hourPx * 6 }
  let cur = { x: grab.x + 70, y: grab.y + 90 }
  const approach = glide(cur, grab, 12)
  const carry = glide(grab, target, 30, 0.04)
  const N = 66
  await page.mouse.move(cur.x, cur.y)
  await sequence(
    page,
    scene,
    'drag',
    N,
    async (i) => {
      if (i < 6) return { cursor: { ...cur, down: false } }
      if (i < 18) {
        cur = approach[i - 6]
        await page.mouse.move(cur.x, cur.y)
        return { cursor: { ...cur, down: false } }
      }
      if (i === 18 || i === 19) {
        if (i === 18) await page.mouse.down()
        return { cursor: { ...cur, down: true } }
      }
      if (i < 50) {
        cur = carry[i - 20]
        await page.mouse.move(cur.x, cur.y, { steps: 2 })
        return { cursor: { ...cur, down: true } }
      }
      if (i === 50) return { cursor: { ...cur, down: true } }
      if (i === 51) {
        await page.mouse.up()
        await page.waitForTimeout(200)
        return { cursor: { ...cur, down: false } }
      }
      if (i === 56) {
        cur = { x: cur.x + 60, y: cur.y + 70 }
        await page.mouse.move(cur.x, cur.y, { steps: 3 })
      }
      return { cursor: { ...cur, down: false } }
    },
    { marks, note: 'Frames 6-17 the pointer reaches the block; 18 press; 20-49 drag from Mon 15:30 to Wed 09:30 (snaps to 15 min); 51 release; 52+ the block sits on Wednesday morning.' },
  )
  await settle(page, 300)
  await page.mouse.move(700, 893)
  await settle(page, 300)
  await shot(page, scene, 'moved', { marks, note: 'After the drag: the sketching block on Wednesday 09:30-12:00.' })
  add({ scene, name: 'drag', kind: 'sequence', frames: N, shows: 'The "Harbour spread" block is dragged from Monday afternoon to Wednesday morning', rects: ['grid', 'block', 'side'], notes: 'Calendar sidebar folded for width. Real pointer events (press 18, release 51); the block is a time block for a task, which moves locally with no dialog. Rect "block" in index.json is its final place.' })
  add({ scene, name: 'moved', kind: 'still', shows: 'Best frame: the week after the move', rects: ['grid', 'block', 'side'], notes: '' })
  if (errors.length) caveats.push(`roll-calendar page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-notes ───────────────────────────────────────────────────────────

// TipTap JSON, by hand: the note bodies the meeting pipeline writes.
const T = {
  text: (text, marks) => ({ type: 'text', text, ...(marks ? { marks: marks.map((type) => ({ type })) } : {}) }),
  p: (...runs) => ({ type: 'paragraph', content: runs.map((r) => (typeof r === 'string' ? T.text(r) : r)) }),
  h: (text, level = 2) => ({ type: 'heading', attrs: { level }, content: [T.text(text)] }),
  li: (...blocks) => ({ type: 'listItem', content: blocks.map((b) => (typeof b === 'string' ? T.p(b) : b)) }),
  ul: (...items) => ({ type: 'bulletList', content: items }),
  b: (text) => T.text(text, ['bold']),
  i: (text) => T.text(text, ['italic']),
}

const MEETING = {
  title: 'Cover review',
  when: 'Monday 7 December 2026, 11:00\u201312:00 (Europe/Lisbon)',
  calendar: 'Tinta Press',
  organizer: 'Marta Quintela',
}

function details(spoke) {
  return T.ul(
    T.li(T.p(T.b('When:'), ` ${MEETING.when}`)),
    T.li(T.p(T.b('Calendar:'), ` ${MEETING.calendar}`)),
    T.li(T.p(T.b('Organizer:'), ` ${MEETING.organizer}`)),
    spoke ? T.li(T.p(T.b('Spoke:'), ' Sam Weatherby, Marta Quintela, Lena Hart')) : T.li(T.p(T.b('Invited:'), ' Marta Quintela, Lena Hart')),
  )
}

/** The draft the pipeline writes the moment the call ends (draft.rs). */
const DRAFT_BODY = {
  type: 'doc',
  content: [
    details(false),
    T.p(T.i('Writing the summary of this call. The transcript is below; this note fills in by itself when the summary is ready.')),
  ],
}

/** The same note, filled in: the starter template's topics and next steps. */
const SUMMARY_BODY = {
  type: 'doc',
  content: [
    details(true),
    T.h('The harbour spread'),
    T.ul(
      T.li('Everyone loved the dawn light across the boats; it stays as drawn.'),
      T.li(T.p('The lighthouse sits too close to the gutter.'), T.ul(T.li('Move it about 2 cm left so it clears the fold in print.'))),
      T.li(T.p(T.b('Decided:'), ' keep the three boats; drop the gulls on the right-hand page.')),
    ),
    T.h("The girl's scarf and the cover"),
    T.ul(
      T.li('Lena wants the scarf to be the one warm colour in every spread.'),
      T.li(T.p(T.b('Decided:'), ' the same ochre as the cover, wherever she appears.')),
      T.li(T.p(T.b('Open:'), ' whether the title sits over the sky or below the horizon.')),
    ),
    T.h('Schedule'),
    T.ul(
      T.li('Chapter four pencils to Marta by Fri 11 Dec.'),
      T.li('Colour for chapters four and five in January; files to the printer on 5 Feb.'),
      T.li(T.p(T.b('Open:'), ' Lena may add a short scene at the lighthouse door; she will say by Wednesday.')),
    ),
    T.h('Next steps'),
    T.ul(
      T.li(T.p(T.b('Sam:'), ' Move the lighthouse left on the harbour spread, by Fri 11 Dec')),
      T.li(T.p(T.b('Sam:'), ' Send the chapter four pencils to Marta, by Fri 11 Dec')),
      T.li(T.p(T.b('Marta:'), ' Send two layouts for the cover title, this week')),
      T.li(T.p(T.b('Lena:'), ' Decide on the lighthouse-door scene, by Wed 9 Dec')),
    ),
  ],
}

const TRANSCRIPT = [
  [0, 1, 'Shall we start with the harbour spread? We all loved it.'],
  [6200, 2, 'The light on the boats is exactly what I had in my head when I wrote it.'],
  [14100, 0, "Thank you. I wasn't sure about the lighthouse, it feels crowded on the right."],
  [22800, 1, "It's close to the gutter. Two centimetres to the left and it clears the fold."],
  [31000, 0, "Easy. I'll move it this week."],
  [35400, 2, 'And the scarf, could it be the ochre from the cover, every time she appears?'],
  [43900, 0, 'Yes, I love that. It makes her easy to find on every page.'],
  [50200, 1, "Lovely. Pencils for chapter four by Friday, then? I'll send two title layouts."],
]

const NOTE = { editor: '.editor', page: '.editor .page', title: '.editor .title', body: '.editor .ProseMirror' }

async function rollNotes() {
  const scene = 'roll-notes'
  // Just after the 11:00 cover review with Marta and Lena.
  const { page, errors, close } = await openStaged({ day: '2026-12-07T12:03:00Z', section: 'notes' })
  await settle(page, 800)
  const noteId = await page.evaluate(
    async ({ m, draft, transcript }) => {
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const { notes } = await window.__jl.mod('/src/lib/notes/notes.svelte.ts')
      const { meetings } = await window.__jl.mod('/src/lib/meetings/meetings.svelte.ts')
      const ended = '2026-12-07T12:00:40Z'
      const note = await api.newNote(null)
      Object.assign(note, { title: m.title, body: draft, tags: ['meeting'], origin: 'meeting', createdAt: ended, updatedAt: ended })
      await api.saveNote(note, null)
      // The call's recording, still being summarised into that note.
      const event = {
        calendarId: 'c-work',
        uid: 'ev-cover-review@example.com',
        title: m.title,
        start: '2026-12-07T11:00:00Z',
        end: '2026-12-07T12:00:00Z',
        tz: 'Europe/Lisbon',
        organizer: 'marta@tintapress.example.com',
        attendees: ['marta@tintapress.example.com', 'lena@lenahart.example'],
        joinUrl: '',
        calendarName: m.calendar,
      }
      const rec = {
        id: 'rec-cover-review',
        event,
        title: m.title,
        startedAt: '2026-12-07T11:00:20Z',
        endedAt: ended,
        stage: { type: 'summarising' },
        templateId: 'tpl-default',
        automatic: false,
        chunks: [],
        partial: [],
        noteId: note.id,
        updatedAt: ended,
      }
      const fm = globalThis.__filmMeetings
      fm.setRecordings([rec, ...fm.recordings()])
      const speakers = [
        { key: 0, label: 'Sam Weatherby', how: { type: 'owner' } },
        { key: 1, label: 'Marta Quintela', email: 'marta@tintapress.example.com', how: { type: 'matched', score: 0.93 } },
        { key: 2, label: 'Lena Hart', email: 'lena@lenahart.example', how: { type: 'matched', score: 0.9 } },
      ]
      fm.setTranscript(note.id, {
        id: 'tr-cover-review',
        noteId: note.id,
        recordingId: rec.id,
        language: 'en',
        backend: 'local',
        speakers,
        segments: transcript.map(([at, speaker, text], i) => ({ startMs: at, endMs: (transcript[i + 1]?.[0] ?? at + 6000) - 100, speaker, text })),
        createdAt: ended,
        updatedAt: ended,
      })
      await meetings.refreshRecordings()
      await notes.refresh?.()
      await notes.openNote(note.id)
      return note.id
    },
    { m: MEETING, draft: DRAFT_BODY, transcript: TRANSCRIPT },
  )
  await settle(page, 900)
  await page.mouse.move(1430, 890)
  // The summary arrives in one write, then the reader scrolls down it.
  fresh(scene, 'fill')
  const N = 66
  const SWAP = 18
  const wheel = easedSteps(330, 36)
  let cur = { x: 1010, y: 560 }
  await page.mouse.move(cur.x, cur.y)
  await sequence(
    page,
    scene,
    'fill',
    N,
    async (i) => {
      if (i === SWAP) {
        await page.evaluate(
          async ({ id, body }) => {
            const { api } = await window.__jl.mod('/src/lib/api.ts')
            const { meetings } = await window.__jl.mod('/src/lib/meetings/meetings.svelte.ts')
            const { mockRaiseChange } = await window.__jl.mod('/src/lib/mock/mock-jobs.ts')
            const fm = globalThis.__filmMeetings
            fm.setRecordings(fm.recordings().map((r) => (r.id === 'rec-cover-review' ? { ...r, stage: { type: 'done' }, updatedAt: '2026-12-07T12:03:00Z' } : r)))
            const note = await api.note(id)
            await api.saveNote({ ...note, body, updatedAt: '2026-12-07T12:03:00Z' }, null)
            mockRaiseChange({ kind: 'note', op: 'updated', id, origin: 'capture' })
            await meetings.refreshRecordings()
          },
          { id: noteId, body: SUMMARY_BODY },
        )
        await page.waitForTimeout(400)
      }
      if (i >= 28 && i < 64) {
        await page.mouse.wheel(0, wheel[i - 28])
        await page.waitForTimeout(40)
      }
      return { cursor: { ...cur, down: false } }
    },
    { marks: NOTE, note: `Frames 0-${SWAP - 1}: the draft, "Writing the summary…"; frame ${SWAP}: the summary lands in one write (as the real pipeline does, no word-by-word typing); ${28}-63 the note scrolls down to the next steps.` },
  )
  await page.evaluate(() => { const s = [...document.querySelectorAll('*')].find((e) => e.scrollTop > 0 && e.closest('.shell-stage')); if (s) s.scrollTop = 0 })
  await settle(page, 400)
  await shot(page, scene, 'summary', { marks: NOTE, note: 'Best frame: the filled-in meeting note, top of the note.' })
  add({ scene, name: 'fill', kind: 'sequence', frames: N, shows: 'The draft fills in: the summary arrives with topics, decisions and next steps, and the note scrolls down', rects: Object.keys(NOTE), notes: `Swap at frame ${SWAP} (one write, no streaming). A cross-fade over 4-6 frames in the edit is honest; a typing effect is not.` })
  add({ scene, name: 'summary', kind: 'still', shows: 'Best frame: the finished note for the cover review with Marta and Lena', rects: Object.keys(NOTE), notes: '' })
  if (errors.length) caveats.push(`roll-notes page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-podcast ─────────────────────────────────────────────────────────

const AT_MS = 18 * 60_000 + 40_000

/** The player opened out over the Feed (the turn's still; the roll call plays
 *  the same episode on the phone, mobile.mjs). */
async function rollPodcast() {
  const scene = 'roll-podcast'
  const art = await lanternPng(await browser(), 800)
  const { page, errors, close } = await openStaged({ day: 'monday', section: 'feed', stage: { lantern: art.dataUrl } })
  await settle(page, 900)
  await page.locator('button.filter', { hasText: 'Podcasts' }).click()
  await settle(page, 500)
  await page.locator('button.side-row', { hasText: LANTERN.show }).first().click()
  await settle(page, 500)
  await page.locator(`text=${LANTERN.episode}`).first().click()
  await settle(page, 900)
  await page.locator('article.story').getByRole('button', { name: /^(Play|Resume)$/ }).first().click()
  await page.waitForFunction(async () => {
    const { player } = await window.__jl.mod('/src/lib/player/player.svelte.ts')
    return player.playing && player.durationMs > 0
  }, null, { timeout: 30000 })
  await page.locator('button[aria-label="Up Next and the picture"]').click()
  await settle(page, 900)
  // The mock's audio is a silent stand-in, capped at 20 minutes, so the
  // element is held and the player's own state says where Sam has got to.
  const at = () =>
    page.evaluate(async ({ ms, dur }) => {
      const { player } = await window.__jl.mod('/src/lib/player/player.svelte.ts')
      const { upnext } = await window.__jl.mod('/src/lib/feed/upnext.svelte.ts')
      document.querySelector('audio, video')?.pause()
      await new Promise((r) => setTimeout(r, 300))
      Object.assign(player, { positionMs: ms, durationMs: dur, playing: true, buffering: false })
      await upnext.report({ what: { type: 'story', id: 'st-17' }, mode: 'listen', positionMs: ms, durationMs: dur, progress: ms / dur, heard: [{ startMs: 0, endMs: ms }] })
    }, { ms: AT_MS, dur: LANTERN.durationMs })
  await at()
  await page.mouse.move(700, 880)
  await settle(page, 400)
  await at()
  const marks = { panel: 'aside.panel[aria-label="Player"]', artwork: 'aside.panel[aria-label="Player"] .art', scrubber: 'aside.panel[aria-label="Player"] .scrubber' }
  await shot(page, scene, 'player', { marks, note: 'Lantern playing at 18:40 of 41:12, the player opened out over Feed.' })
  add({ scene, name: 'player', kind: 'still', shows: 'Best frame: Lantern playing at 18:40, the player opened out over Feed, with the show artwork', rects: Object.keys(marks), notes: 'Artwork: rollcall-art.mjs, as in the Monday beat.' })
  if (errors.length) caveats.push(`roll-podcast page errors: ${errors.join(' | ')}`)
  await close()
}

// ── roll-read ────────────────────────────────────────────────────────────

async function rollRead() {
  const scene = 'roll-read'
  // The book: the Hound in the reader, in its own words, scrolled like a page
  // being read.
  {
    const { page, errors, close } = await openStaged({ day: 'monday', section: 'library', prefs: { 'jatayu.sidebar.folded': '["library"]' }, stage: { book: ROLL_BOOK_EDITS } })
      await settle(page, 800)
    await page.evaluate(async () => {
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const { reader } = await window.__jl.mod('/src/lib/reader/reader.svelte.ts')
      const { files: found } = await api.listFiles({ text: 'Hound', kinds: ['document'] })
      await reader.openFile(found[0].id)
    })
    await settle(page, 1200)
    if (await page.locator('button[aria-label="Contents"][aria-pressed="true"]').count()) {
      await page.locator('button[aria-label="Contents"]').click()
      await settle(page, 500)
    }
    // Chapter I at the top of the column.
    await page.evaluate(() => {
      const flow = document.querySelector('.flow')
      const h = [...flow.querySelectorAll('h1, h2, h3')].find((e) => /Chapter I\./.test(e.textContent))
      if (h) flow.scrollTop += h.getBoundingClientRect().top - flow.getBoundingClientRect().top - 48
    })
    await page.mouse.move(1380, 860)
    await settle(page, 500)
    const marks = { reader: '.flow', column: '.flow .column', title: '.pane-title' }
    await shot(page, scene, 'book', { marks, note: 'The Hound of the Baskervilles in the reader (opened from the Library), Chapter I at the top. Library sidebar folded, contents closed.' })
    fresh(scene, 'book-scroll')
    const fb = await box(page, '.flow')
    const cur = { x: fb.x + fb.width * 0.82, y: fb.y + fb.height * 0.55 }
    await page.mouse.move(cur.x, cur.y)
    const wheel = easedSteps(560, 44)
    const N = 54
    await sequence(
      page,
      scene,
      'book-scroll',
      N,
      async (i) => {
        if (i >= 5 && i < 49) {
          await page.mouse.wheel(0, wheel[i - 5])
          await scrollSettled(page, '.flow')
        }
        return { cursor: { ...cur, down: false } }
      },
      { marks, note: 'Frames 5-48: the column scrolls 560 px by wheel (smooth, eased). The reader is one scrolling column; there is no page curl.' },
    )
    add({ scene, name: 'book', kind: 'still', shows: 'The Hound of the Baskervilles open in the reader, Chapter I', rects: Object.keys(marks), notes: '' })
    add({ scene, name: 'book-scroll', kind: 'sequence', frames: N, shows: 'The novel scrolls smoothly under the reader\'s hand', rects: Object.keys(marks), notes: 'Pointer rests over the column (wheel scrolling).' })
    if (errors.length) caveats.push(`roll-read (book) page errors: ${errors.join(' | ')}`)
    await close()
  }
  // The newsletter: Feed, Newsletters, The Margin's latest issue opens.
  {
    const { page, errors, close } = await openStaged({ day: 'monday', section: 'feed', stage: { letterHtml: newsletterHtml } })
      await settle(page, 800)
    await page.locator('button.filter', { hasText: 'Newsletters' }).click()
    await settle(page, 700)
    const item = page.locator(`text=${NEWSLETTER.title}`).first()
    await item.waitFor({ timeout: 5000 })
    await page.mouse.move(1380, 860)
    await settle(page, 300)
    fresh(scene, 'letter-open')
    const ib = await item.boundingBox()
    let cur = { x: ib.x + ib.width * 0.6, y: ib.y + 330 }
    const path = glide(cur, { x: ib.x + ib.width * 0.42, y: ib.y + ib.height * 0.5 }, 16)
    const wheel = easedSteps(260, 24)
    const N = 66
    await page.mouse.move(cur.x, cur.y)
    await sequence(
      page,
      scene,
      'letter-open',
      N,
      async (i) => {
        if (i >= 4 && i < 20) {
          cur = path[i - 4]
          await page.mouse.move(cur.x, cur.y)
        } else if (i === 21) {
          await page.mouse.down()
          return { cursor: { ...cur, down: true } }
        } else if (i === 22) {
          await page.mouse.up()
          await page.waitForSelector('text=Last January I made a promise', { timeout: 5000 }).catch(() => {})
          await settle(page, 300)
        } else if (i === 32) {
          cur = { x: 1110, y: 620 }
          await page.mouse.move(cur.x, cur.y, { steps: 4 })
        } else if (i >= 38 && i < 62) {
          await page.mouse.wheel(0, wheel[i - 38])
          await page.waitForTimeout(40)
        }
        return { cursor: { ...cur, down: false } }
      },
      { marks: { list: '.shell-stage', story: 'article.story', body: 'article.story iframe' }, note: 'Frames 4-19 pointer to "Drawing the same tree for a year"; 21 press, 22 release: the issue opens (drawing at the top); 38-61 the issue scrolls a little.' },
    )
    add({ scene, name: 'letter-open', kind: 'sequence', frames: N, shows: 'A newsletter opens in Feed: The Margin, "Drawing the same tree for a year", with a pencil drawing', rects: ['list', 'story', 'body'], notes: 'Press 21, release 22.' })
    if (errors.length) caveats.push(`roll-read (letter) page errors: ${errors.join(' | ')}`)
    await close()
  }
}

// ── roll-life ────────────────────────────────────────────────────────────

/** One app's board as it opens, on its painted card. */
async function board({ section, name, marks, ready, act, note, shows, notes = '' }) {
  const scene = 'roll-life'
  const { page, errors, close } = await openStaged({ day: 'monday', section })
  await page.locator(ready).first().waitFor()
  await settle(page, 900)
  if (act) await act(page)
  await page.mouse.move(700, 893)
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
    ready: 'text=Health at a glance',
    marks: { pane: '.shell-stage', glance: card('Health at a glance') },
    note: 'Health, Overview, Monday 08:15: the day at a glance on its painted card, and the body.',
    shows: 'Health as it opens: last night, activity and mood at a glance, and the body below',
    notes: "No conditions, medicines or glucose: the mock persona's are emptied in the staged world.",
  })

const money = () =>
  board({
    section: 'money',
    name: 'money',
    ready: 'text=This month in figures',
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

// ── roll-files ───────────────────────────────────────────────────────────

const PROJECT = 'Lighthouse book'
/** The girl in the scarf. A folder is narrowed by name with every letter typed,
 *  and says "No files match." when nothing is left: this one is, and it is what
 *  the word is about. */
const COVER = 'Cover, ochre scarf.png'

function projectFiles() {
  // Dated back from Monday 7 Dec: the newest work first in the grid.
  const day = (d, h, m = 0) => `2026-${d < 7 ? '12' : '11'}-${String(d < 7 ? d : d).padStart(2, '0')}T${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:00Z`
  const when = {
    'Ch 4 — harbour.png': day(4, 17, 20),
    'Ch 4 — lighthouse.png': day(4, 15, 5),
    'Ch 4 — boats.png': day(3, 11, 40),
    'Ch 3 — final.png': day(3, 9, 10),
    [COVER]: day(2, 16, 30),
    'Palette.png': day(2, 10, 15),
  }
  // Under a megabyte, so a tile draws the picture itself (FileThumb's SMALL_ORIGINAL).
  const kb = { 'Ch 4 — harbour.png': 912, 'Ch 4 — lighthouse.png': 804, 'Ch 4 — boats.png': 768, 'Ch 3 — final.png': 986, [COVER]: 742, 'Palette.png': 418 }
  return [
    ...sketches
      .map((s) => ({ ...s, name: s.name === 'Cover, rough 2.png' ? COVER : s.name }))
      .map((s) => ({ name: s.name, svg: s.svg, w: s.w, h: s.h, dir: PROJECT, size: kb[s.name] * 1000, at: when[s.name] })),
    {
      name: 'Author call.md',
      dir: PROJECT,
      size: 2_610,
      at: day(1, 12, 30),
      text: '# Notes from the author call\n\n- The girl is braver in chapter four than she knows.\n- Lena wants the lighthouse to feel like a person.\n- Keep the sea quiet until the storm in chapter six.\n',
    },
    {
      name: 'Schedule.md',
      dir: PROJECT,
      size: 1_840,
      at: '2026-11-30T09:00:00Z',
      text: "# The Keeper's Daughter — schedule\n\n- Chapter 3: colour, done\n- **Chapter 4: pencils to Marta by Fri 11 Dec**\n- Chapter 5: roughs by Fri 18 Dec\n- Cover: final by 15 Jan\n- Files to the printer: 5 Feb\n",
    },
    { name: 'Manuscript.pdf', dir: PROJECT, size: 1_284_000, at: '2026-11-26T10:00:00Z' },
    { name: 'Contract.pdf', dir: PROJECT, size: 412_000, at: '2026-11-18T16:00:00Z' },
    // The rest of a studio, so the page Sam starts from is somebody's.
    ...loose.map((s, i) => ({ name: s.name, svg: s.svg, w: s.w, h: s.h, dir: '', size: [872_000, 640_000][i], at: [day(4, 10, 20), day(1, 18, 5)][i] })),
    { name: 'Rate card 2027.pdf', dir: '', size: 96_000, at: day(2, 9, 0) },
    { name: 'Portfolio, winter.pdf', dir: '', size: 8_410_000, at: '2026-11-27T14:00:00Z' },
    { name: 'Invoice 041.pdf', dir: 'Invoices', size: 71_000, at: '2026-11-20T09:00:00Z' },
    { name: 'Invoice 042.pdf', dir: 'Invoices', size: 72_000, at: '2026-12-02T09:00:00Z' },
    { name: 'Licence, spring cover.pdf', dir: 'Licences', size: 118_000, at: '2026-11-12T09:00:00Z' },
    { name: 'Tide table, Cascais.pdf', dir: 'Reference', size: 204_000, at: '2026-11-09T09:00:00Z' },
    { name: 'Lighthouses, notes.md', dir: 'Reference', size: 3_100, at: '2026-11-10T09:00:00Z', text: '# Lighthouses\n\n- Cabo Raso: red cap, white tower.\n' },
  ]
}

/**
 * The words of the book, as much of them as the search needs: Lena Hart's
 * picture-book manuscript, written for the film. The scarf Marta asked about in
 * the mail beat is on page 13 and nowhere else: one word, one line.
 */
const MANUSCRIPT = [
  { title: 'Chapter one', page: 2, lines: [
    [2, 'On the last rock before the sea there was a light, and under the light there lived a girl.'],
    [3, 'Nothing on the island was brighter, and nothing on it was older.'],
    [4, 'Every evening she counted the boats out, and every morning she counted them home.'],
  ] },
  { title: 'Chapter two', page: 5, lines: [
    [5, 'Her father kept the lamp. She kept her father company.'],
    [6, 'There are a hundred and twelve steps, and she had a name for nearly all of them.'],
    [7, 'The sea said the same thing all night, and she never minded.'],
  ] },
  { title: 'Chapter three', page: 8, lines: [
    [8, 'Then came a morning with no wind at all, and a boat that was not hers to count.'],
    [10, 'It had no name on its side and nobody in it.'],
  ] },
  { title: 'Chapter four', page: 12, lines: [
    [12, 'The first light fell across the harbour, one boat at a time.'],
    [13, 'She tied the ochre scarf twice and ran to the boats.'],
    [14, 'Nobody else was awake but the gulls.'],
  ] },
]

const WORD = 'scarf'

/** Files with Sam's folder open, and the words of the book in its search. */
async function openProject({ viewport = { width: 1440, height: 900 }, folded = false, dpr } = {}) {
  const staged = await openStaged({ day: 'monday', section: 'files', stage: { manuscript: MANUSCRIPT }, viewport, dpr, ...(folded ? { prefs: { 'jatayu.sidebar.folded': '["files"]' } } : {}) })
  const { page } = staged
  await settle(page, 800)
  await page.evaluate(async ({ list, dir }) => {
    globalThis.__filmFiles.add(list)
    const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
    await files.reload()
    await files.openFolder(dir)
  }, { list: projectFiles(), dir: PROJECT })
  await page.locator('.tile').nth(9).waitFor()
  await page.waitForFunction(() => [...document.querySelectorAll('main .tile img')].every((el) => el.complete && el.naturalWidth))
  await page.mouse.move(viewport.width - 10, viewport.height - 10)
  await settle(page, 900)
  return staged
}

/** Where some of the words on the page are, in CSS px. */
const wordsAt = (page, sel, what) =>
  page.locator(sel).first().evaluate((el, what) => {
    const node = [...el.childNodes].find((n) => n.nodeType === 3 && n.data.includes(what))
    if (!node) throw new Error(`"${what}" is not in "${el.textContent}"`)
    const range = document.createRange()
    range.setStart(node, node.data.indexOf(what))
    range.setEnd(node, node.data.indexOf(what) + what.length)
    const r = range.getBoundingClientRect()
    return { x: r.x, y: r.y, w: r.width, h: r.height }
  }, what)

/**
 * The search, at the speed it happens: a letter every three frames, Enter, and
 * what is found a third of a second after the last letter. The app waits that
 * long before it looks (files.svelte.ts: 250 ms for names, 350 for what is in
 * them), and a photograph takes longer than that, so those two waits are held
 * here until their frame. The folder's own files are narrowed at once, as they
 * are here.
 *
 * At 3x, for the film stands so near to the line that 2x would be soft; the
 * sidecar, which counts 2, is put right after it.
 */
async function searchShot(name, size, why) {
  const scene = 'roll-files'
  const { page, errors, close } = await openProject({ ...size, dpr: 3 })
  const field = 'input[data-search]'
  await page.locator(field).focus()
  await page.evaluate(() => {
    const [set, clear] = [window.setTimeout.bind(window), window.clearTimeout.bind(window)]
    const held = new Map()
    let n = -1
    window.setTimeout = (fn, ms, ...rest) => {
      if (ms !== 250 && ms !== 350) return set(fn, ms, ...rest)
      held.set(--n, () => fn(...rest))
      return n
    }
    window.clearTimeout = (id) => (held.delete(id) ? undefined : clear(id))
    window.__letGo = () => {
      Object.assign(window, { setTimeout: set, clearTimeout: clear })
      for (const fn of held.values()) fn()
      held.clear()
    }
  })
  await settle(page, 400)
  fresh(scene, name)
  const [FIRST, EVERY, ENTER, FOUND, N] = [4, 3, 20, 27, 32]
  const hits = 'section[aria-label="Found inside documents"]'
  const first = `${hits} li:first-child`
  const marks = { bar: '.bar .field', pane: '.shell-stage', heading: `${hits} h2`, first: `${first} .hit`, file: `${first} .hit-file`, line: `${first} .hit-snippet`, cover: '.tile' }
  await sequence(
    page,
    scene,
    name,
    N,
    async (i) => {
      const letter = (i - FIRST) / EVERY
      if (Number.isInteger(letter) && letter >= 0 && letter < WORD.length) await page.keyboard.press(WORD[letter])
      if (i === ENTER) await page.keyboard.press('Enter')
      if (i === FOUND) {
        await page.evaluate(() => window.__letGo())
        await page.locator(first).waitFor()
        const found = await page.locator(`${hits} .hit-file`).allTextContents()
        if (found.join() !== 'Manuscript.pdf') throw new Error(`the search found ${found.join(', ') || 'nothing'}`)
        await settle(page, 500)
        marks.word = await wordsAt(page, `${first} .hit-snippet`, WORD)
      }
      await page.waitForTimeout(60)
      return {}
    },
    { marks, note: `Inside "${PROJECT}", the caret in the search: "${WORD}" typed, a letter every ${EVERY} frames from ${FIRST}; ${ENTER} Enter; ${FOUND}+ what was found inside documents, over the one file whose name has the word: Manuscript.pdf, page 13, the line with the word in it. The app does not mark the word: "word" is where it is, for the film to underline.` },
  )
  const sidecar = join(SHOTS, scene, name, 'index.json')
  const meta = JSON.parse(readFileSync(sidecar, 'utf8'))
  const k = 3 / meta.dpr
  const larger = (r) => r && { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }
  const rects = Object.fromEntries(Object.entries(meta.rects).map(([what, r]) => [what, larger(r)]))
  writeFileSync(sidecar, JSON.stringify({ ...meta, width: meta.width * k, height: meta.height * k, dpr: 3, rects }, null, 2))
  add({ scene, name, kind: 'sequence', frames: N, shows: `"${WORD}" is typed into the search of Files, and the manuscript comes up with the line it is in`, rects: [...Object.keys(marks)], notes: `Letters from ${FIRST}, Enter ${ENTER}, found ${FOUND}. ${why}` })
  if (errors.length) caveats.push(`roll-files (${name}) page errors: ${errors.join(' | ')}`)
  await close()
}

/** The turn's picture: the folder as it stands. */
async function rollFolder() {
  const scene = 'roll-files'
  const { page, errors, close } = await openProject()
  await shot(page, scene, 'folder', { marks: { grid: '.shell-stage', first: '.tile', cover: `.tile:has-text("${COVER}")`, colour: '.tile:has-text("Ch 3 — final")' }, note: "Inside 'Lighthouse book' (the picture book The Keeper's Daughter): pencil sketches, a coloured spread, the cover rough, the palette, notes, the manuscript and contract." })
  add({ scene, name: 'folder', kind: 'still', shows: "Best frame: the open project folder, thumbnails of the sketches and colour work", rects: ['grid', 'first', 'cover', 'colour'], notes: 'Push in on the thumbnails.' })
  if (errors.length) caveats.push(`roll-files (folder) page errors: ${errors.join(' | ')}`)
  await close()
}

// Both in a smaller window than the rest, so that the field, which stands in
// the middle of the bar, and the line it finds, at the left of the page, are
// near enough to be read together. The film's is the shape of its window; the
// 9:16 cut's is as narrow as the app still lays out as a window.
const search = () => searchShot('search', { viewport: { width: 1240, height: 680 } }, 'A 1240x680 window at 3x, so that the field and what is found are read together.')
const searchTall = () => searchShot('search-tall', { viewport: { width: 720, height: 856 }, folded: true }, 'For the 9:16 cut: a 720x856 window at 3x, its sidebar folded, so that the field and what is found stand over each other.')

async function rollFiles() {
  await search()
  await searchTall()
  await rollFolder()
}

// ── Runner ───────────────────────────────────────────────────────────────

const SCENES = {
  mail: rollMail,
  rail: rollRail,
  calendar: rollCalendar,
  files: rollFiles,
  notes: rollNotes,
  podcast: rollPodcast,
  read: rollRead,
  life: rollLife,
  // one board of roll-life, or one shot of roll-files, by itself
  health,
  money,
  screentime,
  search,
  'search-tall': searchTall,
  folder: rollFolder,
}

const want = process.argv.slice(2)
const run = want.length ? want : ['mail', 'calendar', 'files', 'notes', 'podcast', 'read', 'life']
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
const order = ['roll-mail', 'roll-calendar', 'roll-notes', 'roll-files', 'roll-podcast', 'roll-read', 'roll-life']
merged.sort((a, b) => order.indexOf(a.scene) - order.indexOf(b.scene))
mkdirSync(SHOTS, { recursive: true })
writeFileSync(MANIFEST, JSON.stringify(merged, null, 2))
if (caveats.length) console.log('caveats:\n' + caveats.join('\n'))
