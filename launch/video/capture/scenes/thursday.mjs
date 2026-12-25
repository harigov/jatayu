// Thursday in the launch film: Sam's screen and the meeting card before Ana's
// 11:00 (thu-card), the notes card after it and the note itself (thu-notes),
// and Ana's email at 16:40 answered through the assistant (thu-mail).
//
// Run from launch/video:
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/thursday.mjs [desk] [card] [notes] [note] [inbox | mail]
// (no arguments: all of it; inbox: Mail's first still alone). Writes
// public/shots/thu-*/ and public/shots/thursday.manifest.json.

import { mkdirSync, writeFileSync, readFileSync, existsSync, rmSync } from 'node:fs'
import { chromium } from 'playwright-core'
import { join } from 'node:path'
import { open, installHelpers, settle, rects, done, SHOTS, writeJson, FILM_CSS, DAYS, BASE, VIEWPORT } from '../lib.mjs'
import { sketches } from './rollcall-art.mjs'
import { meetingCard, notesCard, shellScript } from './thursday-panel.mjs'
import { installWorld, checkWorld, ANA_ADDR, ANA_HTML, SUBJECT, ASK, DRAFT_HTML, REPLY, LETTER_URL, paragraphsAsLines } from './thursday-mail.mjs'

const want = new Set(process.argv.slice(2))
const all = want.size === 0
const MANIFEST = join(SHOTS, 'thursday.manifest.json')

// Entries are merged by scene/name so one part can be re-run alone.
const manifest = existsSync(MANIFEST) ? JSON.parse(readFileSync(MANIFEST, 'utf8')) : []
function record(entry) {
  const at = manifest.findIndex((e) => e.scene === entry.scene && e.name === entry.name)
  if (at >= 0) manifest[at] = entry
  else manifest.push(entry)
}

// ── Capture helpers that take their own DPR and clip ─────────────────────

/** Rects of `marks` in image pixels, relative to `clip` when there is one. */
async function marksIn(page, marks, dpr, clip) {
  const out = await rects(page, marks, dpr)
  const vp = page.viewportSize()
  const box = clip ?? { x: 0, y: 0, width: vp.width, height: vp.height }
  // Relative to the clip, and cut to what is in the image (a pane that
  // scrolls can hold an element taller than the window).
  for (const [k, r] of Object.entries(out)) {
    if (!r) continue
    const x0 = Math.max(0, r.x - box.x * dpr)
    const y0 = Math.max(0, r.y - box.y * dpr)
    const x1 = Math.min(box.width * dpr, r.x - box.x * dpr + r.w)
    const y1 = Math.min(box.height * dpr, r.y - box.y * dpr + r.h)
    out[k] = x1 > x0 && y1 > y0 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null
  }
  return out
}

/** One still: <scene>/<name>.png + .json, at `dpr`, optionally clipped and with alpha. */
async function still(page, scene, name, { marks = {}, note = '', clip, omitBackground = false, dpr = 2 } = {}) {
  const dir = join(SHOTS, scene)
  mkdirSync(dir, { recursive: true })
  await page.screenshot({ path: join(dir, `${name}.png`), clip, omitBackground, animations: 'disabled', caret: 'hide' })
  const vp = page.viewportSize()
  const meta = {
    width: Math.round((clip?.width ?? vp.width) * dpr),
    height: Math.round((clip?.height ?? vp.height) * dpr),
    dpr,
    alpha: omitBackground,
    rects: await marksIn(page, marks, dpr, clip),
    note,
  }
  writeFileSync(join(dir, `${name}.json`), JSON.stringify(meta, null, 2))
  return meta
}

/**
 * A frame sequence: <scene>/<name>/0000.(jpg|png) + index.json. `step(i)` makes
 * frame i's change and may return { cursor: {x, y, down} } in CSS px of the
 * page; the cursor track is written in image px, relative to `clip`. `events`
 * names the frames at which things happen, for the film to time itself by.
 */
async function frames(page, scene, name, count, step, { fps = 30, marks = {}, events, note = '', clip, omitBackground = false, png = false, dpr = 2, settleMs = 0 } = {}) {
  const dir = join(SHOTS, scene, name)
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  const cursor = []
  const ext = png || omitBackground ? 'png' : 'jpg'
  for (let i = 0; i < count; i++) {
    const r = (await step(i, count)) ?? {}
    if (r.cursor) {
      cursor.push({
        i,
        x: Math.round((r.cursor.x - (clip?.x ?? 0)) * dpr),
        y: Math.round((r.cursor.y - (clip?.y ?? 0)) * dpr),
        down: !!r.cursor.down,
      })
    }
    if (settleMs) await page.waitForTimeout(settleMs)
    // THU_PREVIEW=n: every step runs, but only every n-th frame is shot (a
    // quick look at a long sequence; not for the film).
    const every = Number(process.env.THU_PREVIEW || 0)
    if (every && i % every && i !== count - 1) continue
    await page.screenshot({
      path: join(dir, `${String(i).padStart(4, '0')}.${ext}`),
      clip,
      omitBackground,
      ...(ext === 'jpg' ? { type: 'jpeg', quality: 92 } : {}),
      animations: 'allow',
      caret: 'initial',
    })
  }
  const vp = page.viewportSize()
  writeJson(join(dir, 'index.json'), {
    frames: count,
    fps,
    ext,
    width: Math.round((clip?.width ?? vp.width) * dpr),
    height: Math.round((clip?.height ?? vp.height) * dpr),
    dpr,
    alpha: omitBackground,
    rects: await marksIn(page, marks, dpr, clip),
    ...(events ? { events } : {}),
    cursor,
    note,
  })
  return dir
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

// ── thu-card / thu-notes: the panel ──────────────────────────────────────

const PANEL_DPR = 3
const PANEL_W = 400

async function openPanel(day, stack, shell = {}) {
  const s = await open({
    day,
    entry: '/panel.html',
    viewport: { width: PANEL_W, height: 1000 },
    dpr: PANEL_DPR,
    init: shellScript(stack, shell),
  })
  await s.page.waitForFunction(() => Number(document.documentElement.dataset.panelHeight) > 0, null, { timeout: 15000 })
  // In-flight entrance (fly in 200 ms) and fonts.
  await settle(s.page, 700)
  return s
}

async function panelHeight(page) {
  return page.evaluate(() => Math.ceil(document.querySelector('.cards').getBoundingClientRect().height))
}

/** Paint the theme's own backdrop behind the page (the browser review look), or take it away. */
async function backdrop(page, on) {
  await page.evaluate((on) => document.body.classList.toggle('mock', on), on)
  await page.waitForTimeout(60)
}

async function captureCard() {
  const { page, errors, close } = await openPanel('thursday', [meetingCard()])
  const h = await panelHeight(page)
  const clip = { x: 0, y: 0, width: PANEL_W, height: h }
  const marks = {
    card: 'section.card',
    kicker: 'section.card .kicker',
    title: 'section.card .title',
    event: 'section.card .scroll > :first-child',
    toRaise: 'section.card .list:has-text("To raise")',
    raisePoint: 'section.card .list button.row',
    worthCovering: 'section.card .list:has-text("Worth covering")',
    actions: 'section.card footer',
    startRecording: 'section.card .act.primary',
  }
  const note =
    'Meeting card in the corner panel, a minute before 11:00: real PanelCard/blocks fed Panel JSON shaped as offers.rs meeting_panel + brief_blocks. Card column is 400 CSS px wide (376 card + 12 px shadow margin each side).'
  await still(page, 'thu-card', 'meeting-card', { clip, omitBackground: true, dpr: PANEL_DPR, marks, note: note + ' Transparent PNG: composite over a desktop/app plate.' })
  await backdrop(page, true)
  await still(page, 'thu-card', 'meeting-card-dusk', { clip, dpr: PANEL_DPR, marks, note: note + ' Over the Dusk theme backdrop.' })
  await backdrop(page, false)

  // "More" opened: the folded Context line shows too (a real press on More).
  await page.locator('section.card button.more').click()
  await page.waitForTimeout(400)
  const h2 = await panelHeight(page)
  await still(page, 'thu-card', 'meeting-card-more', {
    clip: { x: 0, y: 0, width: PANEL_W, height: h2 },
    omitBackground: true,
    dpr: PANEL_DPR,
    marks: { ...marks, context: 'section.card .list:has-text("Last time")' },
    note: note + ' After pressing More: the folded Context line is shown. Transparent PNG.',
  })
  console.log('thu-card errors:', errors)
  await close()
  record({ scene: 'thu-card', name: 'meeting-card', kind: 'still', shows: 'Meeting card (corner panel): "Meeting · in 1 min", Studio plans, 11:00–12:00 Today at Ferreira Studio, Ana Ferreira; Who’s coming; summary; To raise "Seneca: time, not control — from Monday" (with Ana); Worth covering "Ana is waiting on your reply about the spring schedule"; Start recording / Not now. Transparent background.', beat: 'Thursday — before the meeting', rects: Object.keys(marks), notes: `${PANEL_W * PANEL_DPR}px wide at DPR ${PANEL_DPR}; alpha PNG for floating over the desktop. Caption: "It remembers what you wanted to raise."` })
  record({ scene: 'thu-card', name: 'meeting-card-dusk', kind: 'still', shows: 'The same meeting card over the Dusk backdrop (opaque).', beat: 'Thursday — before the meeting', rects: Object.keys(marks), notes: 'Use where an opaque plate is easier than compositing.' })
  record({ scene: 'thu-card', name: 'meeting-card-more', kind: 'still', shows: 'Meeting card with More opened: adds Context "Last time you settled on twelve prints for the series, not eight."', beat: 'Thursday — before the meeting', rects: [...Object.keys(marks), 'context'], notes: 'Optional alternate; taller. Alpha PNG.' })
}

async function captureNotesCard() {
  const { page, errors, close } = await openPanel('thursdayAfter', [notesCard()], { manual: true })
  // The card's height changes once it says "All sorted" (no Accept all,
  // a body line): clip to the tallest state so every frame is the same size.
  const h = await panelHeight(page)
  const clip = { x: 0, y: 0, width: PANEL_W, height: h + 40 }
  const marks = {
    card: 'section.card',
    kicker: 'section.card .kicker',
    note: 'section.card .scroll > :first-child',
    actionItems: 'section.card .proposals',
    item1: 'section.card .proposals li:nth-child(1)',
    item2: 'section.card .proposals li:nth-child(2)',
    item3: 'section.card .proposals li:nth-child(3)',
    accept1: 'section.card .proposals li:nth-child(1) button.accept',
    accept2: 'section.card .proposals li:nth-child(2) button.accept',
    reject3: 'section.card .proposals li:nth-child(3) button.reject',
    actions: 'section.card footer',
  }
  const before = await marksIn(page, marks, 1)
  const note = 'Notes card after the meeting: real PanelCard + ProposalsBlock fed Panel JSON shaped as notescard.rs card(); presses answered as notescard.rs decide does.'
  await still(page, 'thu-notes', 'notes-card', { clip, omitBackground: true, dpr: PANEL_DPR, marks, note: note + ' Before any press. Transparent PNG.' })

  // Where each button is, in CSS px, for a real mouse.
  const centre = (r) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 })
  const targets = [centre(before.accept1), centre(before.accept2), centre(before.reject3)]
  const start = { x: 236, y: clip.height - 8 }
  // Timeline (frames at 30 fps): glide to a button (~14 frames), press (2),
  // release, hold while it answers (~10); three times; then hold on All sorted.
  const plan = []
  let at = { ...start }
  const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)
  plan.push(...Array.from({ length: 6 }, () => ({ ...at, down: false })))
  for (const [n, t] of targets.entries()) {
    const from = { ...at }
    const glide = n === 0 ? 16 : 13
    for (let k = 1; k <= glide; k++) {
      const e = ease(k / glide)
      plan.push({ x: from.x + (t.x - from.x) * e, y: from.y + (t.y - from.y) * e, down: false })
    }
    plan.push({ ...t, down: true, press: 'down' })
    plan.push({ ...t, down: true })
    plan.push({ ...t, down: false, press: 'up' })
    // The service answers about 130 ms after the press (4 frames): the
    // head's busy spinner shows until then.
    plan.push(...Array.from({ length: 3 }, () => ({ ...t, down: false })))
    plan.push({ ...t, down: false, answer: true })
    plan.push(...Array.from({ length: 8 }, () => ({ ...t, down: false })))
    at = { ...t }
  }
  plan.push(...Array.from({ length: 24 }, () => ({ ...at, down: false })))

  await page.mouse.move(start.x, start.y)
  await frames(
    page,
    'thu-notes',
    'notes-decide',
    plan.length,
    async (i) => {
      const p = plan[i]
      // A frame takes far longer to capture than the 33 ms it stands for, so
      // the pointer is nudged a pixel every frame it rests: the page's
      // hover hold (HOVER_IDLE_MS) would otherwise lapse on the wall clock
      // and set the expiry bar draining while, on film, the pointer is on
      // the card. The track records the resting point.
      const nudge = i % 2 ? 0.6 : -0.6
      await page.mouse.move(p.x + nudge, p.y)
      if (p.press === 'down') await page.mouse.down()
      if (p.press === 'up') await page.mouse.up()
      if (p.answer) await page.evaluate(() => window.__filmFlush())
      await page.waitForTimeout(40)
      return { cursor: { x: p.x, y: p.y, down: p.down } }
    },
    { clip, omitBackground: true, dpr: PANEL_DPR, marks, note: note + ' Real mouse: check, check, cross; ends on "All sorted · 2 added to your tasks". Alpha PNG frames at DPR 3. Cursor track in image px (the film draws the pointer).' },
  )
  await page.waitForTimeout(300)
  await still(page, 'thu-notes', 'notes-card-sorted', { clip, omitBackground: true, dpr: PANEL_DPR, marks: { card: 'section.card', title: 'section.card .title', body: 'section.card .body', actionItems: 'section.card .proposals' }, note: note + ' End state: All sorted · 2 added to your tasks. Transparent PNG.' })
  const actions = await page.evaluate(() => window.__filmActions.map((a) => a.action))
  console.log('thu-notes presses:', actions, 'errors:', errors)
  await close()
  record({ scene: 'thu-notes', name: 'notes-card', kind: 'still', shows: 'Notes card: "Meeting notes", Studio plans, note excerpt, Action items (Send Ana the revised spring timeline · Tomorrow; Book the print test at Gráfica Lumen · Tue; Draft the April invoice), Accept all / Open notes. Transparent.', beat: 'Thursday — after', rects: Object.keys(marks), notes: `DPR ${PANEL_DPR}, alpha.` })
  record({ scene: 'thu-notes', name: 'notes-decide', kind: 'sequence', frames: plan.length, shows: 'A real mouse ticks item 1 (Added), ticks item 2 (Added), crosses item 3 (Dismissed); the card turns green: "All sorted · 2 added to your tasks".', beat: 'Thursday — after', rects: Object.keys(marks), notes: 'Alpha PNG frames at DPR 3 (1200 px wide), 30 fps; cursor track included (draw the pointer in the film). Rects are of the start state.' })
  record({ scene: 'thu-notes', name: 'notes-card-sorted', kind: 'still', shows: 'Notes card end state: "All sorted · 2 added to your tasks", two Added, one Dismissed.', beat: 'Thursday — after', rects: ['card', 'title', 'body', 'actionItems'], notes: `DPR ${PANEL_DPR}, alpha; same clip as notes-card.` })
}

// ── The main window ─────────────────────────────────────────────────────

/*
 * lib.mjs launches Chrome with SwiftShader, and a 2880x1800 frame of the glass
 * theme takes many seconds that way on a loaded machine. The main window's
 * scenes open the roll call's kind of browser instead (headless, on the GPU,
 * the same pixels in a fraction of a second), with the same context as lib's
 * `open` -- the pinned clock, the seeded Math.random, Dusk, en-GB in Lisbon --
 * and with the staged world in place before the first navigation, which lib's
 * `open` has no hook for. THU_SWIFTSHADER=1 falls back to software.
 */
const SEED_SCRIPT = `(() => {
  let seed = 42
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
})()`

// A tooltip comes after half a second of rest, and a captured frame takes
// longer than that to take: at film speed the pointer never rests so long.
const MAIN_CSS = `${FILM_CSS}
  .tooltip { display: none !important; }
`

let mainBrowser
async function openMain({ day, section, prefs = {}, dpr = 2 }) {
  mainBrowser ??= chromium.launch({
    executablePath: '/usr/bin/google-chrome',
    headless: true,
    args: [
      '--no-sandbox',
      '--disable-extensions',
      '--no-first-run',
      '--font-render-hinting=none',
      '--hide-scrollbars',
      '--lang=en-GB',
      ...(process.env.THU_SWIFTSHADER
        ? ['--disable-gpu']
        : ['--use-angle=vulkan', '--enable-features=Vulkan', '--ignore-gpu-blocklist', '--enable-gpu-rasterization']),
      // As lib's: a sandboxed frame of its own process gets the scale factor
      // twice over, and an email is drawn in half its width.
      '--disable-features=IsolateSandboxedIframes',
    ],
    env: { ...process.env, LANG: 'en_GB.UTF-8', LANGUAGE: 'en_GB:en', LC_ALL: 'en_GB.UTF-8' },
  })
  const b = await mainBrowser
  const context = await b.newContext({
    viewport: VIEWPORT,
    deviceScaleFactor: dpr,
    timezoneId: 'Europe/Lisbon',
    locale: 'en-GB',
    colorScheme: 'dark',
    reducedMotion: 'no-preference',
  })
  await context.clock.setFixedTime(new Date(DAYS[day] ?? day))
  await context.addInitScript(SEED_SCRIPT)
  await context.addInitScript(`(() => { try { const p = ${JSON.stringify({ 'jatayu.theme': 'dusk', ...prefs })}; for (const k in p) localStorage.setItem(k, p[k]) } catch {} })()`)
  await installWorld(context)
  const page = await context.newPage()
  page.setDefaultTimeout(120_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (m) => {
    if (m.type() === 'error' && /film stage/.test(m.text())) errors.push(m.text())
  })
  await page.goto(`${BASE}/?theme=dusk&section=${section}&unlocked`, { waitUntil: 'domcontentloaded', timeout: 180_000 })
  await page.addStyleTag({ content: MAIN_CSS })
  // The dev server hands over some hundreds of modules, slowly when others ask too.
  await page
    .locator('.shell')
    .first()
    .waitFor({ timeout: 180_000 })
    .catch((e) => {
      throw new Error([`the app did not open: ${errors.join(' | ')}`, e.message].join('\n'))
    })
  checkWorld(context)
  await installHelpers(page)
  // What the shell asks for once and Sam has long answered: a recovery code.
  await page.evaluate(async () => {
    const { onboarding } = await window.__jl.mod('/src/lib/onboarding/onboarding.svelte.ts')
    await onboarding.tookUp('recovery')
  })
  await settle(page, 800)
  return { page, context, errors, close: () => context.close() }
}

// ── thu-card: Sam's screen, before 11:00 ─────────────────────────────────

const PROJECT = 'Lighthouse book'

/** The picture book's folder as it is on Thursday: the roll call's files, and chapter four worked on since. */
function projectFiles() {
  const at = {
    'Ch 4 — harbour.png': '2026-12-10T10:32:00Z',
    'Ch 4 — lighthouse.png': '2026-12-09T16:45:00Z',
    'Ch 4 — boats.png': '2026-12-08T11:40:00Z',
    'Ch 3 — final.png': '2026-12-03T09:10:00Z',
    'Cover, rough 2.png': '2026-12-02T16:30:00Z',
    'Palette.png': '2026-12-02T10:15:00Z',
  }
  // Under a megabyte, so a tile draws the picture itself (FileThumb's SMALL_ORIGINAL).
  const kb = { 'Ch 4 — harbour.png': 938, 'Ch 4 — lighthouse.png': 816, 'Ch 4 — boats.png': 768, 'Ch 3 — final.png': 986, 'Cover, rough 2.png': 742, 'Palette.png': 418 }
  const missed = sketches.filter((s) => !at[s.name])
  if (missed.length) throw new Error(`no date for ${missed.map((s) => s.name).join(', ')}`)
  return [
    ...sketches.map((s) => ({ name: s.name, svg: s.svg, w: s.w, h: s.h, dir: PROJECT, size: kb[s.name] * 1000, at: at[s.name] })),
    { name: 'Author call.md', dir: PROJECT, size: 2_610, at: '2026-12-01T12:30:00Z', text: '# Notes from the author call\n' },
    { name: 'Schedule.md', dir: PROJECT, size: 1_840, at: '2026-11-30T09:00:00Z', text: "# The Keeper's Daughter — schedule\n" },
    { name: 'Manuscript.pdf', dir: PROJECT, size: 1_284_000, at: '2026-11-26T10:00:00Z' },
    { name: 'Contract.pdf', dir: PROJECT, size: 412_000, at: '2026-11-18T16:00:00Z' },
  ]
}

async function captureDesk() {
  const { page, errors, close } = await openMain({ day: 'thursday', section: 'files', prefs: { 'jatayu:assistant-open': '0' } })
  await page.evaluate(async (list) => {
    globalThis.__filmFiles.add(list)
    const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
    await files.reload()
  }, projectFiles())
  await settle(page, 900)
  await page.locator(`.folder:has(.name:text-is("${PROJECT}"))`).first().click()
  await page.locator('.tile').nth(5).waitFor()
  await page.mouse.move(1430, 890)
  await settle(page, 1200)
  const marks = { grid: '.shell-stage', first: '.tile', cover: '.tile:has-text("Cover, rough 2")' }
  await still(page, 'thu-card', 'desk', { marks, note: 'Sam at work on the chapter four drawings, a minute before 11:00 on Thursday: the picture book’s folder in Files.' })
  console.log('desk errors:', errors)
  await close()
  record({ scene: 'thu-card', name: 'desk', kind: 'still', shows: 'Files, the "Lighthouse book" folder on Thursday at 10:59: the chapter four sketches worked on this week, the cover rough, the palette, the manuscript.', beat: 'Thursday — before the meeting', rects: Object.keys(marks), notes: '1440x900 @2x. What the meeting card lands on. The same folder as roll-files/folder, on Thursday.' })
}

// ── thu-notes: the note itself, in Notes ─────────────────────────────────

const h2 = (text) => ({ type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text }] })
/** A bullet; `parts` are strings or [text, 'bold']. */
const li = (...parts) => ({
  type: 'listItem',
  content: [
    {
      type: 'paragraph',
      content: parts.map((p) => (Array.isArray(p) ? { type: 'text', text: p[0], marks: [{ type: p[1] }] } : { type: 'text', text: p })),
    },
  ],
})
const ul = (...items) => ({ type: 'bulletList', content: items })

/**
 * The note the meeting pipeline writes, in the shape of the meeting template
 * (`crates/jatayu-core/src/meeting/template.rs`): a section per topic with
 * "Decided:" / "Open:" lines, then "Next steps" as "**Name:** what, by when".
 * Its first two lines are the notes card's excerpt (`glance`).
 */
const MEETING_NOTE = {
  id: 'n-film-studio-plans',
  title: 'Studio plans',
  body: {
    type: 'doc',
    content: [
      h2('Spring timeline for the print series'),
      ul(
        li('Agreed the timeline: print test in January, drawings by February, launch in April.'),
        li('Ana leads the prints; you do the drawings.'),
        li(['Open:', 'bold'], ' a launch evening at the studio or at the bookshop.'),
      ),
      h2('Time, not control'),
      ul(
        li('You raised Seneca’s point from Monday: we don’t lack time, we waste it.'),
        li('So guard time, not control. Ana wants it for the series’ introduction.'),
      ),
      h2('The spring schedule'),
      ul(
        li('The timeline above answers Ana’s question about the spring schedule.'),
        li(['Open:', 'bold'], ' when to pick this up next week — to settle by email.'),
      ),
      h2('Next steps'),
      ul(
        li(['You:', 'bold'], ' Send Ana the revised spring timeline, by Fri 11 Dec'),
        li(['You:', 'bold'], ' Book the print test at Gráfica Lumen, by Tue 15 Dec'),
        li(['You:', 'bold'], ' Draft the April invoice'),
        li(['Ana Ferreira:', 'bold'], ' Ask the bookshop about a launch evening'),
      ),
    ],
  },
  tags: ['meeting'],
  pinned: false,
  attachments: [],
  origin: 'meeting',
  createdAt: '2026-12-10T12:01:00Z',
  updatedAt: '2026-12-10T12:01:00Z',
}

/**
 * The rest of the list: what Sam has met about since, in the world the roll
 * call set. By the seed's title: its new one, its day, its first lines.
 * The mock dates its own notes back from now, so some would sit on the very
 * hour with Ana.
 */
const NOTES_BESIDE = {
  'Planning with Ana': {
    // The meeting card's "you last met on 19 November".
    at: '2026-11-19T12:05:00Z',
    lines: ['Twelve prints for the series, not eight. Ana asks the bookshop first.'],
  },
  'Onboarding review': {
    title: 'Cover review',
    at: '2026-12-07T12:03:00Z',
    lines: ['Everyone loved the dawn light across the boats; it stays as drawn.'],
  },
  'Call with Priya': { at: '2026-12-07T11:48:00Z' },
  'Quarterly planning': {
    title: 'Print check with Rui',
    at: '2026-11-30T10:40:00Z',
    lines: ['The blues came out beautifully. Two thousand in March.'],
  },
}

async function captureNote() {
  const { page, errors, close } = await openMain({ day: 'thursdayAfter', section: 'notes', prefs: { 'jatayu:assistant-open': '0' } })
  const missed = await page.evaluate(
    async ({ note, beside }) => {
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const { notes } = await window.__jl.mod('/src/lib/notes/notes.svelte.ts')
      const { meetings } = await window.__jl.mod('/src/lib/meetings/meetings.svelte.ts')
      await api.saveNote(note, null)
      await notes.refresh()
      const missed = []
      for (const [was, now] of Object.entries(beside)) {
        const row = notes.list.find((n) => n.title === was)
        if (!row) {
          missed.push(was)
          continue
        }
        const full = JSON.parse(JSON.stringify(await api.note(row.id)))
        full.title = now.title ?? was
        full.createdAt = full.updatedAt = now.at
        if (now.lines) full.body = { type: 'doc', content: now.lines.map((text) => ({ type: 'paragraph', content: [{ type: 'text', text }] })) }
        await api.saveNote(full, null)
      }
      await notes.refresh()
      // The list as it is filtered by its own "Meetings" chip.
      meetings.recordings = []
      notes.setOrigin('meeting')
      await notes.openNote(note.id)
      return missed
    },
    { note: MEETING_NOTE, beside: NOTES_BESIDE },
  )
  if (missed.length) throw new Error(`no such notes: ${missed.join(', ')}`)
  await settle(page, 1200)
  const marks = {
    editor: '.ProseMirror',
    title: 'textarea, input.title, h1',
    seneca: '.ProseMirror li:has-text("Seneca")',
    nextSteps: '.ProseMirror h2:has-text("Next steps")',
  }
  await still(page, 'thu-notes', 'meeting-note', { dpr: 2, marks, note: 'The meeting note in Notes (injected through api.saveNote, origin meeting).' })
  console.log('note errors:', errors)
  await close()
  record({ scene: 'thu-notes', name: 'meeting-note', kind: 'still', shows: 'Notes: the "Studio plans" meeting note — Spring timeline for the print series, Time, not control (the Seneca point), The spring schedule, Next steps (You: Send Ana the revised spring timeline…, Book the print test at Gráfica Lumen…, Draft the April invoice; Ana Ferreira: …); Sam’s other meetings in the list beside it.', beat: 'Thursday — after', rects: Object.keys(marks), notes: '1440x900 at DPR 2. Notes already written.' })
}

// ── thu-mail ─────────────────────────────────────────────────────────────

const ANA_THREAD = 'th-film-ana'
/** The rail a little narrower than its 380 default, so the reading pane has room for the reply. */
const RAIL_W = Number(process.env.THU_RAIL || 352)
const ANA_MSG = 'msg-film-ana'

/** Ana's email into the Studio inbox, the inbox tidied, the calendar for next week, a fresh chat. */
async function stageMail(page) {
  return page.evaluate(
    async ({ ANA_ADDR, ANA_HTML, SUBJECT, ANA_THREAD, ANA_MSG }) => {
      const mm = await window.__jl.mod('/src/lib/mock/mock-mail.ts')
      const { seed, ME, mailboxId } = mm.__film
      // Nothing waiting on a reply or a nudge above her: those groups are the
      // follow-up pass's, and today it has nothing to say.
      for (const t of seed.threads) t.followUp = null
      // The seed's assistant draft "Re: Ana's birthday" opens itself on
      // another thread; it is not this week's.
      mm.mockDiscardDraft('draft-2')
      // The roll call's thread, which its Monday dated "last Friday": the
      // same Friday from here, and read since.
      const at4 = seed.threads.findIndex((t) => t.id === globalThis.__filmOpenThread)
      if (at4 < 0) throw new Error('no thread of the chapter four sketches')
      const threeDays = (iso) => new Date(new Date(iso).getTime() - 3 * 86_400_000).toISOString()
      const four = seed.threads[at4]
      for (const m of [...seed.messages.values()]) {
        if (m.threadId === four.id) seed.messages.set(m.id, { ...m, date: threeDays(m.date), flags: { ...m.flags, seen: true } })
      }
      seed.threads[at4] = { ...four, lastDate: threeDays(four.lastDate), unreadCount: 0 }
      // Her email: a thread of its own, holding only this message.
      const at = '2026-12-10T15:52:00Z'
      const text = 'Hi Sam, Lovely chat today! When can we pick this up next week — and what was that Seneca thing you mentioned? Ana'
      const message = {
        id: ANA_MSG,
        accountId: 'acct-google',
        threadId: ANA_THREAD,
        messageIdHeader: `${ANA_MSG}@ferreira.example.com`,
        date: at,
        from: ANA_ADDR,
        to: [{ name: 'Sam Weatherby', email: ME.email }],
        cc: [],
        bcc: [],
        replyTo: [],
        subject: SUBJECT,
        snippet: text.slice(0, 120),
        flags: { seen: false, answered: false, flagged: false, draft: false, deleted: false },
        labels: [],
        hasAttachments: false,
        size: 2140,
        category: 'important',
        pack: { account: 'acct-google', pack: 'pack-acct-google', offset: 0, len: 0 },
        invite: null,
      }
      seed.messages.set(ANA_MSG, message)
      seed.bodies.set(ANA_MSG, ANA_HTML)
      seed.threads.push({
        id: ANA_THREAD,
        accountId: 'acct-google',
        subject: SUBJECT,
        participants: [ANA_ADDR],
        lastDate: at,
        messageCount: 1,
        unreadCount: 1,
        category: 'important',
        snoozedUntil: null,
        snippet: message.snippet,
        starred: false,
        hasAttachments: false,
        sortedAs: { category: 'needs-you', message: ANA_MSG },
      })
      seed.threadMailboxes.set(ANA_THREAD, [mailboxId('acct-google', 'inbox')])

      // Next week as Sam has it: Tuesday 10:00 and Wednesday 15:00 are free.
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const ev = (title, start, end, location = '') =>
        api.createEvent('c-google-work', { title, description: '', location, start, end, allDay: false, tz: 'Europe/Lisbon', attendees: [] })
      await ev('Chapter five: inking', '2026-12-15T13:00:00Z', '2026-12-15T17:00:00Z')
      await ev('Paper samples at Gráfica Lumen', '2026-12-16T10:00:00Z', '2026-12-16T12:00:00Z', 'Gráfica Lumen')
      await ev('Sailing class', '2026-12-16T18:30:00Z', '2026-12-16T20:00:00Z', 'Doca de Belém')
      const week = await api.events({ from: '2026-12-14', to: '2026-12-18' })
      const busy = (d, h) =>
        week.some((e) => !e.allDay && new Date(e.start) < new Date(`${d}T${h}:30:00Z`) && new Date(e.end) > new Date(`${d}T${h}:00:00Z`))

      // A fresh conversation in the rail.
      const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
      await agent.startThread()

      const { mockRaiseChange } = await window.__jl.mod('/src/lib/mock/mock-jobs.ts')
      mockRaiseChange({ kind: 'thread', op: 'updated', origin: 'mock-sync' })
      return {
        week: week.map((e) => `${e.start.slice(0, 16)} ${e.allDay ? '(all day) ' : ''}${e.title}`),
        tue10free: !busy('2026-12-15', '10'),
        wed15free: !busy('2026-12-16', '15'),
      }
    },
    { ANA_ADDR, ANA_HTML, SUBJECT, ANA_THREAD, ANA_MSG },
  )
}

/** The assistant's turn, step by step: frame index -> what happens. */
function turnPlan(weekCount) {
  const call = (id, name, args) => ({ type: 'toolStarted', callId: id, name, arguments: args })
  const fin = (id, name, summary, extra = {}) => ({ type: 'toolFinished', callId: id, name, ok: true, summary, ...extra })
  const words = REPLY.split(/(?<= )/)
  const plan = []
  // [frame, events, extra]
  plan.push([0, []]) // the ask, thinking
  plan.push([5, [call('c1', 'read_thread', { thread_id: ANA_THREAD })]])
  plan.push([9, [fin('c1', 'read_thread', '')]])
  plan.push([11, [call('c2', 'search_conversations', { query: 'Seneca' })]])
  plan.push([15, [fin('c2', 'search_conversations', '1 result')]])
  plan.push([17, [call('c3', 'list_events', { from: '2026-12-14', to: '2026-12-18' })]])
  plan.push([21, [fin('c3', 'list_events', `${weekCount} results`)]])
  plan.push([23, [call('c4', 'web_search', { query: 'Seneca letter 1 On saving time' })]])
  plan.push([28, [fin('c4', 'web_search', '5 results')]])
  plan.push([30, [call('c5', 'read_web_page', { url: LETTER_URL })]])
  // The page's own <title>, as summary.rs reports a page read (webpage::title_of).
  plan.push([35, [fin('c5', 'read_web_page', 'Seneca, Letter 1: On saving time - Open Letters')]])
  plan.push([37, [call('c6', 'draft_reply', { message_id: ANA_MSG, body_html: DRAFT_HTML })]])
  plan.push([43, [fin('c6', 'draft_reply', `drafted draft Re: ${SUBJECT}`, { mailLink: { threadId: ANA_THREAD, subject: `Re: ${SUBJECT}` } })], 'draft'])
  let f = 45
  for (let i = 0; i < words.length; i += 3) plan.push([f++, words.slice(i, i + 3).map((text) => ({ type: 'delta', text }))])
  plan.push([f + 1, [{ type: 'finished', messageId: 'film-thu-reply' }], 'finished'])
  return { plan, frames: f + 16 }
}

/** The assistant's draft, saved as draft_reply saves one: a reply to Ana's message, marked as the assistant's. */
async function saveDraft(page) {
  await page.evaluate(
    async ({ ANA_MSG, LINES }) => {
      const mm = await window.__jl.mod('/src/lib/mock/mock-mail.ts')
      const mw = await window.__jl.mod('/src/lib/mail/mailwrite.ts')
      const d = mm.mockNewDraft({ account: 'acct-google', inReplyTo: ANA_MSG, signatureHtml: '' })
      const { own, quoted } = mw.splitQuoted(d.bodyHtml)
      d.bodyHtml = mw.joinQuoted(mw.withOwnWords(own, LINES), quoted)
      d.origin = { type: 'assistant', conversation: 'film-thursday' }
      mm.mockSaveDraft(d)
      const { mockRaiseChange } = await window.__jl.mod('/src/lib/mock/mock-jobs.ts')
      mockRaiseChange({ kind: 'thread', op: 'updated', origin: 'mock-sync' })
    },
    { ANA_MSG, LINES: paragraphsAsLines(DRAFT_HTML) },
  )
}

async function captureMail({ inboxOnly = false } = {}) {
  const { page, errors, close } = await openMain({
    // Ten minutes after the picture-book pitch (15:00 to 16:30, opening-data.mjs).
    day: '2026-12-10T16:40:00Z',
    section: 'mail',
    prefs: { 'jatayu:assistant-open': '1', 'jatayu.sidebar.folded': '["mail"]', 'jatayu:assistant-width': String(RAIL_W) },
  })
  // The rows come some seconds after the page.
  await page.locator('.thread-rows [data-thread]').nth(6).waitFor()
  const staged = await stageMail(page)
  console.log('next week:', staged)
  if (!staged.tue10free || !staged.wed15free) throw new Error('the two times are not free')
  // Out of Mail and back in, so its board counts what the list now holds.
  const nav = (id) => page.locator(`[data-shortcut="go:${id}"]`).first()
  await nav('notes').click()
  await settle(page, 600)
  await nav('mail').click()
  const row = page.locator(`[data-thread="${ANA_THREAD}"]`)
  await row.waitFor()
  await page.getByText('Mail at a glance').waitFor()
  await page.mouse.move(700, 893)
  await settle(page, 900)

  const marks = {
    anaRow: `[data-thread="${ANA_THREAD}"]`,
    rail: 'aside[aria-label="Jatayu"]',
    composer: 'aside[aria-label="Jatayu"] textarea',
  }
  await still(page, 'thu-mail', 'inbox', { marks, note: 'Thursday 16:40: Ana Ferreira’s “Today” at the top of the inbox (unread), the Jatayu rail open and empty.' })
  record({ beat: 'Thursday — the email', scene: 'thu-mail', name: 'inbox', kind: 'still', shows: 'Mail, Thursday 16:40: Ana Ferreira “Today” — “Hi Sam, Lovely chat today! When can we pick this up next week…” unread at the top; rail open, empty.', rects: Object.keys(marks), notes: '1440x900 @2x.' })
  if (inboxOnly) {
    console.log('mail errors:', errors)
    return close()
  }

  // Open her email: a real click on the row.
  await row.click()
  await page.locator('article.message').first().waitFor()
  await settle(page, 1200)
  const threadMarks = {
    ...marks,
    anaMessage: 'article.message.open',
    threadTitle: 'h1:text-is("Today")',
  }
  await still(page, 'thu-mail', 'thread', { marks: threadMarks, note: 'Ana’s email open beside the inbox; the rail empty, ready.' })

  // Sam types the ask into the rail -- real keystrokes, one per frame.
  const box = page.locator(marks.composer)
  await box.click()
  const lead = 4
  const tail = 10
  const boxRect = (await rects(page, { composer: marks.composer }, 1)).composer
  const typingCursor = { x: boxRect.x + boxRect.w - 40, y: boxRect.y + boxRect.h / 2 + 2 }
  await frames(
    page,
    'thu-mail',
    'ask-typing',
    lead + ASK.length + tail,
    async (i) => {
      const k = i - lead
      if (k >= 0 && k < ASK.length) await box.pressSequentially(ASK[k])
      return { cursor: { ...typingCursor, down: false } }
    },
    { fps: 20, marks: threadMarks, events: { first: lead, last: lead + ASK.length - 1 }, note: 'Real keystrokes into the rail composer, one character per frame (play at ~20 fps ≈ 20 characters a second; retime freely). Enter is never pressed. Pointer parked beside the box.' },
  )

  // Sent: the box empties and the turn is streamed through the store's own
  // fold (beginSpoken/applySpoken), with the real tool names.
  const weekCount = staged.week.length
  const { plan, frames: turnFrames } = turnPlan(weekCount)
  const when = (what) => plan.find(([, , extra]) => extra === what)[0]
  const at = new Map(plan.map(([f, events, extra]) => [f, { events, extra }]))
  await box.fill('')
  await page.evaluate(async (ask) => {
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    agent.beginSpoken(ask)
    agent.applySpoken({ type: 'started', messageId: 'film-thu-reply' })
  }, ASK)
  await frames(
    page,
    'thu-mail',
    'assistant-turn',
    turnFrames,
    async (i) => {
      const step = at.get(i)
      // The live readout ("Thinking… 4s") is now minus startedAt, and now is
      // pinned: move startedAt back as the film's turn goes on, so the
      // seconds climb to the 19 s the finished turn reports.
      if (!step || step.extra !== 'finished') {
        await page.evaluate(async (ms) => {
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          const t = agent.turns.at(-1)
          if (t && t.role === 'assistant' && t.phase !== 'done') t.startedAt = Date.now() - ms
        }, Math.round((Math.min(i, turnFrames - 17) / (turnFrames - 17)) * 18_400))
      }
      if (step) {
        if (step.extra === 'draft') {
          await saveDraft(page)
          // The card lands on this frame, however long the page takes over it.
          await page.locator('article.draft').first().waitFor()
        }
        await page.evaluate(async (events) => {
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          for (const e of events) agent.applySpoken(e)
        }, step.events)
        if (step.extra === 'finished') {
          // The clock is pinned: give the turn the 19 s it took.
          await page.evaluate(async () => {
            const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
            const t = agent.turns.at(-1)
            if (t) {
              t.endedAt = Date.now()
              t.startedAt = t.endedAt - 19_000
            }
          })
        }
      }
      return { cursor: { ...typingCursor, down: false } }
    },
    { fps: 15, events: { steps: 5, draft: when('draft'), folded: when('finished') }, marks: { ...threadMarks, ask: 'article.turn.user', reply: 'article.turn.assistant' }, note: 'The assistant’s turn streamed through the real fold: read_thread, search_conversations, list_events, web_search, read_web_page, draft_reply (each card running, then done), then the reply; on finishing the steps fold under “Worked for 19s · 6 steps”. The draft lands in the thread as a draft card when draft_reply finishes. Play at ~15 fps.' },
  )
  await settle(page, 800)
  const turnMarks = {
    ...threadMarks,
    ask: 'article.turn.user',
    reply: 'article.turn.assistant',
    worked: 'button.worked',
    draftCard: 'article.draft',
  }
  await still(page, 'thu-mail', 'turn-done', { marks: turnMarks, note: 'The turn finished: “Worked for 19s · 6 steps” folded, the reply under it; the draft is a card under Ana’s message.' })

  // Unfold the steps (a real press) to show each tool card, draft_reply's with its link.
  await page.locator('button.worked').click()
  await settle(page, 500)
  const stepMarks = { ...turnMarks, steps: 'article.turn.assistant .steps', draftReplyCard: 'article.turn.assistant .steps > :last-child' }
  await still(page, 'thu-mail', 'turn-steps', { marks: stepMarks, note: 'Steps unfolded: Read thread · Searched conversations · Listed events · Searched the web for “Seneca letter 1 On saving time” · Read openletters.example · Drafted reply (drafted draft Re: Today →).' })

  // The card's link opens the thread with the draft (mail.openFromElsewhere),
  // and the reply opens inline: "Drafted by Jatayu. Check it before sending.".
  const link = page.locator('article.turn.assistant .steps button.link').last()
  const linkBox = (await rects(page, { link: 'article.turn.assistant .steps button.link' }, 1)).link
  await link.click()
  await page.locator('.inline-reply').waitFor()
  await settle(page, 1200)
  // Fold the steps again for the hero frame, and bring Ana's message back
  // into view above the reply (opening it scrolled the pane to the reply).
  await page.locator('button.worked').click()
  await page.mouse.move(700, 893)
  const fit = await page.evaluate(() => {
    let el = document.querySelector('article.message')
    while (el && !(el.scrollHeight > el.clientHeight + 4 && /(auto|scroll)/.test(getComputedStyle(el).overflowY))) el = el.parentElement
    if (!el) return null
    const over = el.scrollHeight - el.clientHeight
    el.scrollTop = 0
    return { over, height: el.clientHeight }
  })
  console.log('reading pane overflow after scrolling to the top:', fit)
  await settle(page, 600)
  const { draftCard: _card, ...shownMarks } = turnMarks // the card has become the open reply
  const finalMarks = {
    ...shownMarks,
    anaMessage: 'article.message.open',
    draft: '.inline-reply',
    draftMark: '.inline-reply .assistant-mark',
    draftLink: '.inline-reply .ProseMirror a',
  }
  await still(page, 'thu-mail', 'drafted', { marks: finalMarks, note: 'Hero frame: Ana’s email, the assistant’s reply open inline under it marked “Drafted by Jatayu. Check it before sending.” (two free times, the Seneca point, the letter’s link), and the rail with the ask and the folded turn.' })
  // The film ends close on the draft (a zoom of 2.3): the same frame at 3x, its
  // rects in the 2x px of the other captures, so it lies exactly over them.
  // Asked of the browser itself: page.screenshot puts the context's own DPR back.
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Emulation.setDeviceMetricsOverride', { ...VIEWPORT, deviceScaleFactor: 3, mobile: false })
  await settle(page, 600)
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' })
  const sharp = Buffer.from(data, 'base64')
  const [sharpW, sharpH] = [sharp.readUInt32BE(16), sharp.readUInt32BE(20)]
  if (sharpW !== VIEWPORT.width * 3 || sharpH !== VIEWPORT.height * 3) throw new Error(`drafted-3x came out ${sharpW}x${sharpH}`)
  writeFileSync(join(SHOTS, 'thu-mail', 'drafted-3x.png'), sharp)
  console.log('mail errors:', errors, 'link at', linkBox)
  await close()

  const base = { beat: 'Thursday — the email' }
  record({ ...base, scene: 'thu-mail', name: 'thread', kind: 'still', shows: 'Ana’s email open in the reading pane beside the list, the Jatayu rail beside it.', rects: Object.keys(threadMarks), notes: 'Start frame for the typing sequence.' })
  record({ ...base, scene: 'thu-mail', name: 'ask-typing', kind: 'sequence', frames: lead + ASK.length + tail, shows: `Sam types in the rail: “${ASK}” (real keystrokes; not sent).`, rects: Object.keys(threadMarks), notes: 'One character per frame; index.json fps 20. JPEG. Cursor parked at the composer.' })
  record({ ...base, scene: 'thu-mail', name: 'assistant-turn', kind: 'sequence', frames: turnFrames, shows: 'The ask sent; the assistant works (Read thread → Searched conversations → Listed events → Searched the web → Read openletters.example → Drafted reply), then replies; steps fold to “Worked for 19s · 6 steps”; a draft card appears under Ana’s email.', rects: ['ask', 'reply', ...Object.keys(threadMarks)], notes: 'index.json fps 15. The first frame follows the last typing frame (box emptied as on send).' })
  record({ ...base, scene: 'thu-mail', name: 'turn-done', kind: 'still', shows: 'Finished turn: the ask, “Worked for 19s · 6 steps”, the reply; draft card in the thread.', rects: Object.keys(turnMarks), notes: '' })
  record({ ...base, scene: 'thu-mail', name: 'turn-steps', kind: 'still', shows: 'Steps unfolded, ending on the real draft_reply card: “Drafted reply · drafted draft Re: Today →”.', rects: Object.keys(stepMarks), notes: 'Use for a push-in on the tool cards.' })
  record({ ...base, scene: 'thu-mail', name: 'drafted', kind: 'still', shows: 'Hero: the inline reply under Ana’s email, “Drafted by Jatayu. Check it before sending.”: “Hi Ana, lovely to see you too. Tuesday at 10:00 or Wednesday at 15:00 both work for me. The Seneca thing… On saving time: openletters.example/seneca/letter-1 — Sam”.', rects: Object.keys(finalMarks), notes: 'drafted-3x.png is the same frame at 4320x2700, for the close view (same rects, in 2x px). Tue 15 10:00 and Wed 16 15:00 are free on the mock calendar (checked at capture).' })
}

// ── run ──────────────────────────────────────────────────────────────────

try {
  if (all || want.has('desk')) await captureDesk()
  if (all || want.has('card')) await captureCard()
  if (all || want.has('notes')) await captureNotesCard()
  if (all || want.has('note')) await captureNote()
  if (all || want.has('mail')) await captureMail()
  else if (want.has('inbox')) await captureMail({ inboxOnly: true })
} finally {
  writeJson(MANIFEST, manifest)
  await done()
  if (mainBrowser) await (await mainBrowser).close()
}
