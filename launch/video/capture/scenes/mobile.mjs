// The mobile group of the launch film: the same app on a phone. Jatayu's
// phone apps are remote clients of the computer that holds the vault, and
// run the same Svelte UI laid out for a phone (docs/mobile.md). Captured from
// the mock backend in the phone layout (`?mobile`, a 390x844 screen at 3x,
// touch), in the roll call's staged world. Run from launch/video:
//
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/mobile.mjs [podcast] [health]
//
// Writes public/shots/mobile/* and public/shots/mobile.manifest.json. See
// ../SHOTS.md. Nothing in ui/ changes.

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { SHOTS, rects as rectsAt, settle } from '../lib.mjs'
import { openPhone, closeMobile, PHONE, PHONE_DPR, EDGES, mobileBrowser } from './mobile-stage.mjs'
import { LANTERN } from './rollcall-stage.mjs'
import { lanternPng } from './rollcall-art.mjs'

const SCENE = 'mobile'
const DIR = join(SHOTS, SCENE)
const MANIFEST = join(SHOTS, 'mobile.manifest.json')
const BEAT = 'On the phone too'

const only = new Set(process.argv.slice(2))
const want = (s) => only.size === 0 || only.has(s)
const manifest = []
const caveats = []
function add(entry) {
  manifest.push({ beat: BEAT, scene: SCENE, ...entry, rects: [...entry.rects, 'statusBar', 'homeIndicator'] })
  console.log(`  ${SCENE}/${entry.name} (${entry.kind}${entry.frames ? `, ${entry.frames} frames` : ''})`)
}

const W = PHONE.width * PHONE_DPR
const H = PHONE.height * PHONE_DPR
/** The phone's own strips (status bar, home indicator; see mobile-stage.mjs),
 *  in every sidecar, so the film can cover or replace them. */
const CHROME = {
  statusBar: { x: 0, y: 0, w: PHONE.width, h: EDGES.top },
  homeIndicator: { x: 0, y: PHONE.height - EDGES.bottom, w: PHONE.width, h: EDGES.bottom },
}
const rects = (page, marks) => rectsAt(page, { ...marks, ...CHROME }, PHONE_DPR)

/** One still at 3x: <name>.png + <name>.json { width, height, dpr, rects, note }. */
async function still(page, name, { marks = {}, note = '' } = {}) {
  mkdirSync(DIR, { recursive: true })
  await page.screenshot({ path: join(DIR, `${name}.png`), animations: 'disabled', caret: 'hide' })
  const meta = { width: W, height: H, dpr: PHONE_DPR, edges: EDGES, rects: await rects(page, marks), note }
  writeFileSync(join(DIR, `${name}.json`), JSON.stringify(meta, null, 2))
}

/**
 * Frames at 3x: <name>/0000.jpg ... + index.json { frames, fps, ext, width,
 * height, dpr, rects, touch, note }. `step(i)` changes the screen for frame i
 * and may return { touch: { x, y, down } } in CSS px: where a fingertip is
 * (headless has none; the film draws one).
 */
async function frames(page, name, n, step, { marks = {}, note = '' } = {}) {
  const dir = join(DIR, name)
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  const touch = []
  for (let i = 0; i < n; i++) {
    const r = (await step(i, n)) ?? {}
    if (r.touch) touch.push({ i, x: Math.round(r.touch.x * PHONE_DPR), y: Math.round(r.touch.y * PHONE_DPR), down: !!r.touch.down })
    await page.waitForTimeout(40)
    await page.screenshot({ path: join(dir, `${String(i).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 92, animations: 'allow', caret: 'hide' })
  }
  writeFileSync(
    join(dir, 'index.json'),
    JSON.stringify({ frames: n, fps: 30, ext: 'jpg', width: W, height: H, dpr: PHONE_DPR, edges: EDGES, rects: await rects(page, marks), touch, note }, null, 2),
  )
}

// ── podcast ──────────────────────────────────────────────────────────────

const PLAYER = '/src/lib/player/player.svelte.ts'
const FROM_MS = 12 * 60_000 + 40_000
const TO_MS = 18 * 60_000 + 40_000
const PANEL = 'aside.panel[aria-label="Player"]'

async function podcast() {
  const b = await mobileBrowser()
  const art = await lanternPng(b, 800)
  const { page, errors, close } = await openPhone({ day: 'monday', section: 'feed', stage: { lantern: art.dataUrl } })
  await settle(page, 900)
  // The episode, through the feed's own store: the film starts on the player.
  await page.evaluate(async () => {
    const { feed } = await window.__jl.mod('/src/lib/feed/feed.svelte.ts')
    await feed.open('st-17')
  })
  const play = page.locator('article.story').getByRole('button', { name: /^(Play|Resume)$/ }).first()
  await play.waitFor()
  await settle(page, 600)
  // Play (a real tap), then the top bar's picture opens the player.
  await play.tap()
  await page.waitForFunction(
    async (P) => {
      const { player } = await window.__jl.mod(P)
      return player.playing && player.durationMs > 0
    },
    PLAYER,
    { timeout: 30_000 },
  )
  await settle(page, 400)
  await page.getByRole('button', { name: /^Open the player/ }).tap()
  await page.locator(PANEL).waitFor()
  await settle(page, 900)
  // On a phone the player's sheet is a shade short of solid, and the show
  // notes under it would print through as a ghost: the page beneath is put
  // out of sight.
  await page.evaluate((sel) => {
    for (let el = document.querySelector(sel); el && !el.matches('.shell, body'); el = el.parentElement)
      for (const other of el.parentElement.children) if (other !== el && !other.id.startsWith('film-')) other.style.visibility = 'hidden'
  }, PANEL)
  // The mock's audio is a silent stand-in (capped at 20 min) and a captured
  // frame takes longer than a frame of film, so the element is held and the
  // player's own state is driven at film speed (as the roll call does):
  // playing, where Sam had got to, and the episode's own length.
  await page.evaluate(async (start) => {
    const el = document.querySelector('audio, video')
    if (el) {
      el.pause()
      el.currentTime = start / 1000
    }
    await new Promise((r) => setTimeout(r, 300))
  }, FROM_MS)
  const report = (ms) =>
    page.evaluate(
      async ({ ms, dur }) => {
        const { upnext } = await window.__jl.mod('/src/lib/feed/upnext.svelte.ts')
        await upnext.report({ what: { type: 'story', id: 'st-17' }, mode: 'listen', positionMs: ms, durationMs: dur, progress: ms / dur, heard: [{ startMs: 0, endMs: ms }] })
      },
      { ms, dur: LANTERN.durationMs },
    )
  const setAt = (ms) =>
    page.evaluate(
      async ({ P, ms, dur }) => {
        const { player } = await window.__jl.mod(P)
        Object.assign(player, { positionMs: ms, durationMs: dur, playing: true, buffering: false })
      },
      { P: PLAYER, ms: Math.round(ms), dur: LANTERN.durationMs },
    )
  await setAt(FROM_MS)
  await report(FROM_MS)
  await settle(page, 400)
  await setAt(FROM_MS)
  await settle(page, 300)
  const marks = {
    panel: PANEL,
    artwork: `${PANEL} .art`,
    titles: `${PANEL} .titles`,
    scrubber: `${PANEL} .scrubber .track`,
    times: `${PANEL} .scrubber .times`,
    transport: `${PANEL} .transport`,
    lower: `${PANEL} section.lower`,
  }

  // The scrubber: playing at film speed, a finger lands on the thumb and
  // draws it forward to 18:40 (touch pointer events, handled by the bar as a
  // finger's are), lifts, and it plays on from there.
  const track = await page.locator(marks.scrubber).boundingBox()
  const thumbX = (ms) => track.x + track.width * (ms / LANTERN.durationMs)
  const sy = track.y + track.height / 2
  const finger = (type, x) =>
    page.evaluate(
      ({ sel, type, x, y }) => {
        const hit = document.querySelector(sel)
        // No finger is really down, so there is none to hold on to.
        hit.setPointerCapture = () => {}
        hit.dispatchEvent(new PointerEvent(type, { pointerId: 7, pointerType: 'touch', isPrimary: true, clientX: x, clientY: y, bubbles: true, cancelable: true }))
      },
      { sel: `${PANEL} .scrubber .hit`, type, x, y: sy },
    )
  const N = 60
  const PRESS = 14
  const RELEASE = 40
  let at = FROM_MS
  const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)
  await frames(
    page,
    'podcast-playing',
    N,
    async (i) => {
      if (i < PRESS) {
        at += 1000 / 30
        await setAt(at)
        return {}
      }
      if (i < RELEASE) {
        // Down on the thumb, then along the bar.
        const x = thumbX(at + (TO_MS - at) * ease((i - PRESS) / (RELEASE - 1 - PRESS)))
        await finger(i === PRESS ? 'pointerdown' : 'pointermove', x)
        return { touch: { x, y: sy, down: true } }
      }
      if (i === RELEASE) {
        const x = thumbX(TO_MS)
        await finger('pointerup', x)
        at = TO_MS
        await setAt(at)
        await report(at)
        await setAt(at)
        return { touch: { x, y: sy, down: false } }
      }
      at += 1000 / 30
      await setAt(at)
      return {}
    },
    {
      marks,
      note: `Playing from ${fmt(FROM_MS)} at film speed (frames 0-${PRESS - 1}); a finger lands on the scrubber's thumb at ${PRESS} and draws it forward to ${fmt(TO_MS)} (${PRESS}-${RELEASE - 1}, eased); lifts at ${RELEASE}; plays on from there (${RELEASE + 1}-${N - 1}). touch[] is the fingertip in image px.`,
    },
  )
  add({
    name: 'podcast-playing',
    kind: 'sequence',
    frames: N,
    shows: `Phone, the player's page: Lantern, "${LANTERN.episode}"; a finger draws the scrubber from ${fmt(FROM_MS)} to ${fmt(TO_MS)} of ${fmt(LANTERN.durationMs)} and it plays on`,
    rects: Object.keys(marks),
    notes: `Touch track in index.json (press ${PRESS}, lift ${RELEASE}): draw a fingertip, not a pointer. Audio is silent in the mock.`,
  })
  if (errors.length) caveats.push(`podcast page errors: ${errors.join(' | ')}`)
  await close()
}

// ── health ───────────────────────────────────────────────────────────────

/**
 * Health as it opens on Saturday early in the evening, with a day's walking
 * behind Sam: in the morning, 7,412 steps would be hard to believe. The staged
 * world has no medicines, conditions or glucose.
 */
async function healthScene() {
  const { page, errors, close } = await openPhone({ day: '2026-12-05T18:40:00Z', section: 'journal' })
  await page.evaluate(async () => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const day = api.healthToday
    api.healthToday = async (date, tz) => {
      const d = await day(date, tz)
      // 18:40: most of the move goal, on foot across Lisbon since lunch.
      if (date === '2026-12-05') d.activity = { ...d.activity, activeKcal: 418, standHours: 9, steps: 7412, distanceM: 5340, flights: 8 }
      return d
    }
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    await app.setSection('health')
  })
  await page.locator('text=Health at a glance').first().waitFor()
  await settle(page, 2500)
  const text = await page.evaluate(() => document.querySelector('.shell').innerText)
  for (const bad of ['Metformin', 'Levothyroxine', 'Calcium', 'Glucose', 'diabetes', 'thyroid', 'Apple', 'Dexcom']) {
    if (text.includes(bad)) caveats.push(`health: "${bad}" is on the page`)
  }
  const marks = {
    glance: '.board .slot:has-text("Health at a glance")',
    bottomBar: 'nav.bottombar',
  }
  await still(page, 'health', {
    marks,
    note: 'Health as it opens on the phone, Saturday 5 Dec 18:40: the day at a glance on its painted card.',
  })
  add({
    name: 'health',
    kind: 'still',
    shows: 'Phone, Health as it opens on Saturday 5 December, 18:40: the day at a glance on its painted card, the body below',
    rects: Object.keys(marks),
    notes: 'No medicines, conditions or glucose on screen (the staged world has none). Bottom bar: Health lit.',
  })
  if (errors.length) caveats.push(`health page errors: ${errors.join(' | ')}`)
  await close()
}

function fmt(ms) {
  const s = Math.floor(ms / 1000)
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

// ════════════════════════════════════════════════════════════════════════

/** This run's entries over the last one's, less any whose file has gone. */
function writeManifest() {
  let old = []
  if (existsSync(MANIFEST)) {
    try {
      old = JSON.parse(readFileSync(MANIFEST, 'utf8'))
    } catch {}
  }
  const made = new Set(manifest.map((m) => `${m.name}|${m.kind}`))
  const there = (m) => existsSync(join(DIR, m.kind === 'sequence' ? join(m.name, 'index.json') : `${m.name}.png`))
  const all = [...old.filter((m) => !made.has(`${m.name}|${m.kind}`) && there(m)), ...manifest]
  all.sort((a, b) => b.name.localeCompare(a.name))
  writeFileSync(MANIFEST, JSON.stringify(all, null, 2))
}

try {
  if (want('podcast')) await podcast()
  if (want('health')) await healthScene()
  writeManifest()
  if (caveats.length) console.log('caveats:\n  ' + caveats.join('\n  '))
} finally {
  await closeMobile()
}
