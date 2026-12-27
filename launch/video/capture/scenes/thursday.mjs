// Thursday in the launch film: Jatayu's own cards, which land on Sam's screen
// before Ana's 11:00 (thu-card) and after it (thu-notes). What is under them is
// the film's own drawing program (src/scenes/Thursday-folio.tsx).
//
// Run from launch/video:
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/thursday.mjs [card] [notes]
// (no arguments: both). Writes public/shots/thu-*/ and
// public/shots/thursday.manifest.json.

import { mkdirSync, writeFileSync, readFileSync, existsSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { open, settle, rects, done, SHOTS, writeJson } from '../lib.mjs'
import { meetingCard, notesCard, shellScript } from './thursday-panel.mjs'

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
  // The pointer on "Start recording", and holding it down, for the film's press.
  const b = (await marksIn(page, { b: marks.startRecording }, 1)).b
  await page.mouse.move(b.x + b.w / 2, b.y + b.h / 2)
  await settle(page, 300)
  await still(page, 'thu-card', 'meeting-card-hover', { clip, omitBackground: true, dpr: PANEL_DPR, marks, note: note + ' The pointer on Start recording.' })
  await page.mouse.down()
  await settle(page, 300)
  await still(page, 'thu-card', 'meeting-card-press', { clip, omitBackground: true, dpr: PANEL_DPR, marks, note: note + ' Start recording held down.' })
  await page.mouse.move(2, 2)
  await page.mouse.up()
  console.log('thu-card errors:', errors)
  await close()
  record({ scene: 'thu-card', name: 'meeting-card', kind: 'still', shows: 'Meeting card (corner panel): "Meeting · in 1 min", Studio plans, 11:00–12:00 Today at Ferreira Studio, Ana Ferreira; Who’s coming; summary; To raise "Seneca: time, not control" (with Ana); Worth covering "Ana is waiting on your reply about the spring schedule"; Start recording / Not now. Transparent background.', beat: 'Thursday — before the meeting', rects: Object.keys(marks), notes: `${PANEL_W * PANEL_DPR}px wide at DPR ${PANEL_DPR}; alpha PNG for floating over the desktop. Caption: "It remembers what you wanted to raise."` })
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

try {
  if (all || want.has('card')) await captureCard()
  if (all || want.has('notes')) await captureNotesCard()
} finally {
  writeJson(MANIFEST, manifest)
  await done()
}
