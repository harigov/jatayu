// Staging for the friday group: scenes `friday` (the desk before the walk) and
// `private` on the desktop, and the clock its phone (friday-phone.mjs) shares.
//
// Everything here happens at capture time, in the browser: the app's own
// stores, its mock commands, and in-flight rewrites of the mock's modules.
// Nothing in ui/ or crates/ is touched. The world is the roll call's
// (rollcall-stage.mjs: Sam's calendars, accounts, projects, no real brand),
// so a screen here agrees with the ones before it, with one edit of its own:
// the vault is called "Sam's vault", as Setup would have had them name it.

import { chromium } from 'playwright-core'
import { BASE, DAYS, FILM_CSS, VIEWPORT, DPR, SHOTS, settle, rects as rectsAt, writeJson } from '../lib.mjs'
import { TRANSFORMS, quietShell } from './rollcall-stage.mjs'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const SEED = `(() => {
  let seed = 42
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
})()`

/** The three files the request is about, sorted as a list sorts them. */
export const PROPOSALS = [
  { name: 'Atelier Mar — proposal.pdf', dir: 'Documents/Proposals', size: 2_184_533, at: '2026-12-07T16:42:00Z' },
  { name: 'Casa Verde Studio — proposal.pdf', dir: 'Documents/Proposals', size: 3_412_870, at: '2026-12-09T10:17:00Z' },
  { name: 'Northlight — proposal.pdf', dir: 'Documents/Proposals', size: 1_906_114, at: '2026-12-08T09:40:00Z' },
]

/** What Sam types on the lock screen: only its dots are seen, but as many as a real one has (the app takes no fewer than 8). */
export const PASSWORD = 'a quiet evening'

/** Edits of this group's own, made after the roll call's to the same module. */
const VAULT = /name:\s*["']My Journal["']/g
const MOCK_PASSWORD = /let mockPassword = ["']jatayu["']/
const MORE = {
  'mock.ts': (js) => {
    if (!VAULT.test(js)) throw new Error('friday stage: the vault’s name was not found in mock.ts')
    if (!MOCK_PASSWORD.test(js)) throw new Error('friday stage: the mock’s password was not found in mock.ts')
    return js.replace(VAULT, 'name: "Sam\u2019s vault"').replace(MOCK_PASSWORD, `let mockPassword = ${JSON.stringify(PASSWORD)}`)
  },
}

// ── A page of the app ────────────────────────────────────────────────────

/**
 * Headless Chrome on the GPU, as the roll call's (a glass frame takes a third
 * of a second, and tens with software rendering on a loaded machine), in a
 * British locale so that times read 15:04.
 */
let own
function browser() {
  own ??= chromium.launch({
    executablePath: '/usr/bin/google-chrome',
    headless: true,
    args: [
      '--no-sandbox',
      '--disable-extensions',
      '--no-first-run',
      '--font-render-hinting=none',
      '--hide-scrollbars',
      '--use-angle=vulkan',
      '--enable-features=Vulkan',
      '--ignore-gpu-blocklist',
      '--enable-gpu-rasterization',
      '--lang=en-GB',
      '--disable-features=IsolateSandboxedIframes',
    ],
    env: { ...process.env, LANG: 'en_GB.UTF-8', LANGUAGE: 'en_GB:en', LC_ALL: 'en_GB.UTF-8' },
  })
  return own
}
export async function closeBrowser() {
  if (own) await (await own).close()
  own = null
}

/**
 * The app pinned to one film day, with the world staged. opts: { day, section,
 * viewport, dpr, prefs, ticking (the clock runs until `filmClock` stops it) }.
 * Fails if any rewrite was not made: one whose path has moved never runs, and
 * says nothing by itself.
 */
export async function openStaged(opts = {}) {
  const b = await browser()
  const when = new Date(DAYS[opts.day] ?? opts.day ?? DAYS.friday)
  const context = await b.newContext({
    viewport: opts.viewport ?? VIEWPORT,
    deviceScaleFactor: opts.dpr ?? DPR,
    timezoneId: 'Europe/Lisbon',
    locale: 'en-GB',
    colorScheme: 'dark',
    reducedMotion: 'no-preference',
  })
  const did = new Map()
  for (const [file, edit] of Object.entries(TRANSFORMS)) {
    await context.route(new RegExp(`/src/lib/mock/${file.replace('.', '\\.')}(\\?|$)`), async (route) => {
      const res = await route.fetch()
      let body = await res.text()
      try {
        body = edit(body)
        body = MORE[file]?.(body) ?? body
        did.set(file, 'ok')
      } catch (e) {
        did.set(file, String(e?.message ?? e))
      }
      await route.fulfill({ response: res, body, headers: { ...res.headers(), 'cache-control': 'no-store' } })
    })
  }
  if (opts.ticking) await context.clock.install({ time: when })
  else await context.clock.setFixedTime(when)
  await context.addInitScript(SEED)
  await context.addInitScript(
    (prefs) => {
      try {
        for (const [k, v] of Object.entries(prefs)) localStorage.setItem(k, v)
      } catch {}
    },
    { 'jatayu.theme': 'dusk', ...(opts.prefs ?? {}) },
  )
  const page = await context.newPage()
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  const q = new URLSearchParams({ theme: 'dusk' })
  if (opts.section) q.set('section', opts.section)
  q.set('unlocked', '')
  await page.goto(`${BASE}/?${q.toString().replace(/=(&|$)/g, '$1')}`, { waitUntil: 'domcontentloaded', timeout: 120_000 })
  // Headless Chrome draws no pointer, and a tooltip under none reads as a slip.
  await page.addStyleTag({ content: `${FILM_CSS} .tooltip { display: none !important; }` })
  await page.locator('.shell').first().waitFor({ timeout: 180_000 })
  const missed = Object.keys(TRANSFORMS).filter((f) => did.get(f) !== 'ok')
  if (missed.length) throw new Error(missed.map((f) => `${f}: ${did.get(f) ?? 'never asked for'}`).join('\n'))
  await quietShell(page)
  await settle(page, 600)
  return { context, page, errors, close: () => context.close() }
}

/** The three proposals, in Files → Documents → Proposals, as a list. */
export async function stageProposals(page) {
  await page.evaluate(async (docs) => {
    const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
    globalThis.__filmFiles.add(docs)
    files.setLayout('list')
    files.setSort('name', false)
    await files.reload()
    files.openFolder('Documents/Proposals')
  }, PROPOSALS)
}

/** What the top bar counts: `data` in place of the mock's. */
export async function stageGlance(page, data) {
  await page.evaluate(async (d) => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { glance } = await window.__jl.mod('/src/lib/shell/glance.svelte.ts')
    api.glance = async () => d
    await glance.refresh()
    if (glance.data?.nextEvent?.id !== d.nextEvent.id) throw new Error('the top bar kept the mock’s counts')
  }, data)
}

// ── Film time ────────────────────────────────────────────────────────────
//
// A captured frame takes a third of a second and a film frame a thirtieth, so
// whatever moves by itself (the bird, a light, the seconds beside "Thinking…")
// would jump. The page's clock is stopped and moved on by hand, and every CSS
// animation is held at the same moment.

/** Stop the page's clock (opened with `ticking`) at `iso`, and move it from there. */
export async function filmClock(page, iso) {
  await page.clock.pauseAt(new Date(iso))
  let now = 0
  return {
    /** Move on by `ms`. `page: false` leaves the page's own clock standing. */
    async on(ms, { page: move = true } = {}) {
      const next = now + ms
      const whole = Math.round(next) - Math.round(now)
      now = next
      if (move && whole > 0) await page.clock.runFor(whole)
    },
    /** Hold every CSS animation at this moment: call after the frame's change, before the picture. */
    hold: () =>
      page.evaluate((t) => {
        const seen = (window.__filmSeen ??= new WeakMap())
        for (const a of document.getAnimations()) {
          const end = Number(a.effect?.getComputedTiming().endTime ?? 0)
          // One that goes on for ever is well into its round, whenever it is met.
          if (!seen.has(a)) seen.set(a, end === Infinity ? t - 36_000 : t)
          const at = t - seen.get(a)
          if (end !== Infinity && at >= end) a.finish()
          else {
            a.pause()
            a.currentTime = at
          }
        }
      }, Math.round(now)),
  }
}

// ── Pictures ─────────────────────────────────────────────────────────────

/** Rects of `marks` (selectors, or CSS-px boxes) in image px; one that is not there is an error. */
async function rects(page, marks, dpr, name) {
  const out = await rectsAt(page, marks, dpr)
  const lost = Object.keys(out).filter((k) => !out[k])
  if (lost.length) throw new Error(`${name}: no rect for ${lost.join(', ')}`)
  return out
}
const size = (page, dpr) => {
  const v = page.viewportSize()
  return { width: v.width * dpr, height: v.height * dpr, dpr }
}

/** One still: <scene>/<name>.png and its sidecar. */
export async function still(page, scene, name, { marks = {}, note = '', dpr = DPR, extra = {} } = {}) {
  mkdirSync(join(SHOTS, scene), { recursive: true })
  await page.screenshot({ path: join(SHOTS, scene, `${name}.png`), animations: 'allow', caret: 'hide' })
  writeJson(join(SHOTS, scene, `${name}.json`), { ...size(page, dpr), ...extra, rects: await rects(page, marks, dpr, name), note })
}

/**
 * Frames: <scene>/<name>/0000.jpg ... and index.json. `step(i)` makes frame
 * i's change and may return { cursor: { x, y, down } } in CSS px. With a film
 * `clock`, `ms` of the film's time pass between frames (`page: false` for a
 * loop: the page's own clock stands). `before` are rects of things the action
 * will have removed by its end. `shoot: false` runs it without pictures.
 */
export async function frames(page, scene, name, n, step, { clock, ms = 1000 / 30, move = true, marks = {}, before = {}, note = '', dpr = DPR, extra = {}, shoot = true, caret = 'hide' } = {}) {
  const dir = join(SHOTS, scene, name)
  if (shoot) {
    rmSync(dir, { recursive: true, force: true })
    mkdirSync(dir, { recursive: true })
  }
  const first = await rectsAt(page, before, dpr)
  const cursor = []
  for (let i = 0; i < n; i++) {
    if (i > 0) await clock?.on(ms, { page: move })
    const r = (await step(i)) ?? {}
    if (r.cursor) cursor.push({ i, x: r.cursor.x * dpr, y: r.cursor.y * dpr, down: !!r.cursor.down })
    if (clock) await clock.hold()
    else await page.waitForTimeout(30)
    if (shoot) await page.screenshot({ path: join(dir, `${String(i).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 92, animations: 'allow', caret })
  }
  await clock?.on(ms, { page: move })
  if (!shoot) return
  const after = await rects(page, marks, dpr, name)
  writeJson(join(dir, 'index.json'), { frames: n, fps: 30, ext: 'jpg', ...size(page, dpr), ...extra, rects: { ...first, ...after }, cursor, note })
}

// ── Boxes and paths ──────────────────────────────────────────────────────

/** A CSS-px rect of the first match, or an error: a sidecar never loses one quietly. */
export async function box(page, selector) {
  const r = await page.locator(selector).first().boundingBox({ timeout: 5000 })
  if (!r) throw new Error(`not on screen: ${selector}`)
  return { x: r.x, y: r.y, w: r.width, h: r.height }
}
export function union(...rs) {
  const x = Math.min(...rs.map((r) => r.x))
  const y = Math.min(...rs.map((r) => r.y))
  return { x, y, w: Math.max(...rs.map((r) => r.x + r.w)) - x, h: Math.max(...rs.map((r) => r.y + r.h)) - y }
}
export const pad = (r, p) => ({ x: r.x - p, y: r.y - p, w: r.w + 2 * p, h: r.h + 2 * p })
export const centre = (r) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 })

/** Eased pointer path from `a` to `b` over `n` steps (CSS px), with a hand's slight arc. */
export function path(a, b, n) {
  const out = []
  for (let i = 0; i <= n; i++) {
    const t = i / n
    const e = t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2
    const arc = Math.sin(Math.PI * t) * Math.min(40, Math.hypot(b.x - a.x, b.y - a.y) * 0.08)
    out.push({ x: a.x + (b.x - a.x) * e, y: a.y + (b.y - a.y) * e - arc })
  }
  return out
}

/** Write `entries` ({ scene, name, kind, ... }) into <group>.manifest.json, over older ones of the same name. */
export function writeManifest(group, entries) {
  const file = join(SHOTS, `${group}.manifest.json`)
  const old = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : []
  const now = entries.map((e) => {
    const side = JSON.parse(readFileSync(e.kind === 'still' ? join(SHOTS, e.scene, `${e.name}.json`) : join(SHOTS, e.scene, e.name, 'index.json'), 'utf8'))
    return { ...e, ...(e.kind === 'sequence' ? { frames: side.frames } : {}), rects: Object.keys(side.rects), size: { width: side.width, height: side.height } }
  })
  const key = (e) => `${e.scene}/${e.name}`
  const names = new Set(now.map(key))
  // An entry whose picture is gone goes with it.
  const there = (e) => existsSync(join(SHOTS, e.scene, e.kind === 'still' ? `${e.name}.png` : e.name))
  writeFileSync(file, JSON.stringify([...old.filter((e) => !names.has(key(e)) && there(e)), ...now], null, 2))
  console.log(`  ${file}`)
}
