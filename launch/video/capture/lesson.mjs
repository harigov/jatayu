#!/usr/bin/env node
// Films one lesson: plays its beats in the real app and writes down what
// happened as pictures and events (`public/lessons/<id>/capture.json`).
// When each thing happens is not decided here: `scripts/lessons.mjs compile`
// puts the events on the narration's own words.
//
//   node capture/lesson.mjs mail              the whole lesson
//   node capture/lesson.mjs mail --only=reply one beat (the others are played,
//                                             not photographed, and kept)
//
// See lessons/README.md for what a lesson file holds.

import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { done, settle } from './lib.mjs'
import { openWorld } from './world.mjs'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)

export class Take {
  constructor(lesson, only) {
    this.lesson = lesson
    this.only = only
    this.dir = join(ROOT, 'public', 'lessons', lesson.id)
    this.surfaces = {}
    this.beats = []
    this.beat = null
    this.n = 0
    this.live = true
  }

  // ── surfaces ─────────────────────────────────────────────────────────
  /** Open a surface, or go back to one that is open. The first is `app`.
   *  opts as `openWorld`, plus kind: 'window' (default), 'phone', 'desk'
   *  (a whole desktop: no window frame round it), or `page` for one made
   *  elsewhere (with `w`, `h`, `dpr`). */
  async use(name, opts) {
    if (!this.surfaces[name]) {
      const phone = opts?.kind === 'phone'
      const viewport = opts?.viewport ?? (phone ? { width: 393, height: 852 } : { width: 1280, height: 800 })
      const dpr = opts?.dpr ?? (phone ? 3 : 2.25)
      const made = opts?.page ? { page: opts.page, errors: [] } : await openWorld({ ...opts, viewport, dpr, mobile: phone })
      this.surfaces[name] = { ...made, kind: opts?.kind ?? 'window', touch: !!opts?.touch, w: viewport.width, h: viewport.height, dpr }
    }
    this.at = name
    return this.page
  }
  get s() {
    return this.surfaces[this.at]
  }
  get page() {
    return this.s.page
  }
  /** Run something in the page. `window.__jl.mod('/src/lib/...')` is there. */
  eval(fn, arg) {
    return this.page.evaluate(fn, arg)
  }
  wait(ms) {
    return this.page.waitForTimeout(ms)
  }
  settle(ms = 350) {
    return settle(this.page, ms)
  }

  // ── what is written down ─────────────────────────────────────────────
  push(e) {
    if (this.beat) this.beat.events.push({ surface: this.at, ...e })
  }
  async #photo(rel) {
    if (!this.live) return
    const file = join(this.dir, rel)
    mkdirSync(dirname(file), { recursive: true })
    const jpg = await this.page.screenshot({ path: file, type: 'jpeg', quality: 95, animations: 'allow', caret: 'initial', timeout: 90000 })
    this.s.last = createHash('md5').update(jpg).digest('hex')
  }
  /** The screen has changed since its last picture, by something that takes
   *  none of its own: show it before pointing at it. */
  async #sync() {
    if (!this.live || !this.beat) return
    const jpg = await this.page.screenshot({ type: 'jpeg', quality: 95, animations: 'allow', caret: 'initial', timeout: 90000 })
    if (createHash('md5').update(jpg).digest('hex') !== this.s.last) await this.show()
  }
  /** Time goes by: the page's clock is still otherwise, so nothing that runs
   *  out (an Undo, a reminder) ever does. */
  async later(seconds) {
    const now = await this.eval(() => Date.now())
    await this.page.context().clock.setFixedTime(new Date(now + seconds * 1000))
    await this.wait(1300)
  }
  async #still() {
    const src = `${this.beat.id}/${String(this.n++).padStart(3, '0')}.jpg`
    await this.#photo(src)
    return src
  }
  /** The rect of a target in picture pixels. A target is a selector, a
   *  Locator, a CSS-pixel rect {x,y,w,h}, or a list of those (their union). */
  async rect(target) {
    const d = this.s.dpr
    if (Array.isArray(target)) {
      const rs = await Promise.all(target.map((t) => this.rect(t)))
      const x = Math.min(...rs.map((r) => r.x))
      const y = Math.min(...rs.map((r) => r.y))
      return { x, y, w: Math.max(...rs.map((r) => r.x + r.w)) - x, h: Math.max(...rs.map((r) => r.y + r.h)) - y }
    }
    if (typeof target === 'object' && 'w' in target) {
      const r = { x: target.x * d, y: target.y * d, w: target.w * d, h: target.h * d }
      if (!Object.values(r).every(Number.isFinite)) throw new Error(`not a place on the page: ${JSON.stringify(target)}`)
      return r
    }
    const loc = (typeof target === 'string' ? this.page.locator(target) : target).first()
    await loc.waitFor({ state: 'visible', timeout: 5000 })
    const b = await loc.boundingBox()
    if (!b) throw new Error(`nothing to see at ${target}`)
    // What is off the picture is not looked at.
    const x = Math.max(0, b.x)
    const y = Math.max(0, b.y)
    return { x: x * d, y: y * d, w: (Math.min(this.s.w, b.x + b.width) - x) * d, h: (Math.min(this.s.h, b.y + b.height) - y) * d }
  }
  async #middle(target, at) {
    const r = await this.rect(target)
    const d = this.s.dpr
    return { x: (r.x + r.w * (at?.x ?? 0.5)) / d, y: (r.y + r.h * (at?.y ?? 0.5)) / d }
  }

  // ── what a lesson does ───────────────────────────────────────────────
  // `on` puts a thing on the narration: a word of the beat's `say` ('snooze',
  // 'snooze#2' for its second time, 'snooze>' for its end), seconds from the
  // beat's start, or 'end'. Without it, it follows what came before.

  /** Show the screen as it is now. */
  async show(o = {}) {
    this.push({ kind: 'still', src: await this.#still(), fade: o.fade ?? 5, on: o.on })
  }
  /** Change something behind the scenes, then show the screen. */
  async change(fn, o = {}) {
    await (typeof fn === 'function' && fn.length === 0 ? fn() : this.eval(fn, o.arg))
    await this.settle(o.settle)
    await this.show(o)
  }
  /** Move the pointer to a target and press it. */
  async click(target, o = {}) {
    const p = await this.#middle(target, o.at)
    await this.page.mouse.move(p.x, p.y)
    await this.wait(140)
    const hover = await this.#still()
    if (o.button === 'right') await this.page.mouse.click(p.x, p.y, { button: 'right' })
    else if (o.double) await this.page.mouse.dblclick(p.x, p.y)
    else await this.page.mouse.click(p.x, p.y)
    if (o.then) await o.then()
    // The ring a pressed key would draw round the button just clicked is
    // noise on film.
    await this.eval(() => document.activeElement?.tagName === 'BUTTON' && document.activeElement.blur())
    await this.settle(o.settle)
    if (o.away) await this.page.mouse.move(o.away.x, o.away.y)
    const after = await this.#still()
    this.push({ kind: 'click', x: p.x * this.s.dpr, y: p.y * this.s.dpr, hover, after, on: o.on, fade: o.fade ?? 4 })
  }
  /** Move the pointer there and leave it. */
  async point(target, o = {}) {
    const p = await this.#middle(target, o.at)
    await this.page.mouse.move(p.x, p.y)
    await this.settle(o.settle ?? 200)
    this.push({ kind: 'point', x: p.x * this.s.dpr, y: p.y * this.s.dpr, after: await this.#still(), on: o.on })
  }
  /** Put the pointer away. */
  hide(o = {}) {
    this.push({ kind: 'hide', on: o.on })
  }
  /** Press a key and show it. keys: what the caps say, e.g. ['Ctrl', 'K'];
   *  label: what it does, in a word or two. */
  async press(key, o = {}) {
    if (o.do) await o.do()
    else await this.page.keyboard.press(key)
    await this.settle(o.settle)
    this.push({ kind: 'key', keys: o.keys ?? [key.length === 1 ? key.toUpperCase() : key], label: o.label, after: await this.#still(), on: o.on, fade: o.fade ?? 4 })
  }
  /** Type into whatever has the focus (or `target`, which is clicked first,
   *  out of sight). A picture for every `every` characters, `cps` a second. */
  async type(text, o = {}) {
    if (o.target) await (typeof o.target === 'string' ? this.page.locator(o.target) : o.target).first().click()
    const dir = `${this.beat.id}/${String(this.n++).padStart(3, '0')}-type`
    const every = o.every ?? 2
    let frames = 0
    for (let i = 0; i < text.length; i += every) {
      await this.page.keyboard.type(text.slice(i, i + every))
      await this.wait(25)
      await this.#photo(`${dir}/${String(frames++).padStart(4, '0')}.jpg`)
    }
    this.push({ kind: 'seq', dir, frames, fps: (o.cps ?? 17) / every, on: o.on, sound: 'type' })
    await this.settle(o.settle ?? 250)
    await this.show({ fade: 3 })
  }
  /** Scroll a target by dy CSS pixels. */
  async scroll(target, dy, o = {}) {
    const loc = (typeof target === 'string' ? this.page.locator(target) : target).first()
    const from = await loc.evaluate((el) => el.scrollTop)
    await this.frames(o.frames ?? 40, (i, n) => loc.evaluate((el, y) => (el.scrollTop = y), from + dy * ease((i + 1) / n)), { on: o.on })
  }
  /** Scroll whatever holds a target until the target is wholly in sight, at
   *  the 'end' (default), 'center' or 'start' of it. Nothing moves when the
   *  target is there already. */
  async reveal(target, o = {}) {
    const loc = (typeof target === 'string' ? this.page.locator(target) : target).first()
    const way = await loc.evaluate((el, at) => {
      let box = el.parentElement
      while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
      if (!box) return 0
      const a = el.getBoundingClientRect()
      const b = box.getBoundingClientRect()
      const gap = 24
      const by = at === 'start' ? a.top - b.top - gap : at === 'center' ? (a.top + a.bottom) / 2 - (b.top + b.bottom) / 2 : a.bottom - b.bottom + gap
      const y = Math.max(0, Math.min(box.scrollHeight - box.clientHeight, box.scrollTop + by))
      window.__jlScroll = { box, from: box.scrollTop, y }
      return y - box.scrollTop
    }, o.to ?? 'end')
    if (Math.abs(way) < 2) return this.#sync()
    await this.frames(o.frames ?? 26, (i, n) => this.eval((k) => {
      const s = window.__jlScroll
      s.box.scrollTop = s.from + (s.y - s.from) * k
    }, ease((i + 1) / n)), { on: o.on })
  }
  /** Drag from one target to another. */
  async drag(from, to, o = {}) {
    const a = await this.#middle(from, o.fromAt)
    const b = await this.#middle(to, o.toAt)
    await this.page.mouse.move(a.x, a.y)
    await this.wait(120)
    const hover = await this.#still()
    this.push({ kind: 'point', x: a.x * this.s.dpr, y: a.y * this.s.dpr, after: hover, on: o.on })
    await this.page.mouse.down()
    const n = o.frames ?? 36
    await this.frames(n, async (i) => {
      const k = ease((i + 1) / n)
      const x = a.x + (b.x - a.x) * k
      const y = a.y + (b.y - a.y) * k
      await this.page.mouse.move(x, y)
      return { x, y, down: true }
    }, {})
    await this.page.mouse.up()
    await this.settle(o.settle)
    await this.show({ fade: 5 })
  }
  /** A moving picture: `step(i, n)` makes picture i; it may return the
   *  pointer's place in CSS pixels. */
  async frames(n, step, o = {}) {
    const dir = `${this.beat.id}/${String(this.n++).padStart(3, '0')}`
    const cursor = []
    for (let i = 0; i < n; i++) {
      const c = await step(i, n)
      if (c && typeof c === 'object' && 'x' in c) cursor.push({ i, x: c.x * this.s.dpr, y: c.y * this.s.dpr })
      await this.wait(o.each ?? 25)
      await this.#photo(`${dir}/${String(i).padStart(4, '0')}.jpg`)
    }
    this.push({ kind: 'seq', dir, frames: n, fps: o.fps ?? 30, on: o.on, cursor, sound: o.sound })
  }
  /** Words arriving a few at a time, as Jatayu's do: `put(textSoFar)`. */
  async stream(text, put, o = {}) {
    const words = text.split(/(?<=\s)/)
    const step = o.words ?? 1
    const n = Math.ceil(words.length / step)
    await this.frames(n, (i) => put(words.slice(0, (i + 1) * step).join('')), { fps: o.fps ?? 12, each: 40, on: o.on })
  }
  /** Get ready to play the assistant's next answer: whatever is sent next in
   *  the assistant is answered by `turn`, not by the demo. */
  expectTurn(o = {}) {
    return this.eval((title) => { window.__jlTurns = { waiting: true, title } }, o.title ?? null)
  }
  /** Play the answer. `script` is a list of
   *    'words' (streamed as Jatayu writes them; markdown)
   *    { tool: 'search_mail', args: {...}, summary: 'Found 3', took: 0.8,
   *      files?: [...], ok?: false }     a step, shown working and then done
   *    { ask: { name, subject, arguments, kind: 'send', canPark } }
   *                                      the approval card; the turn waits
   *                                      there until `turn` is called again
   *    { hold: 0.5 }                     nothing for a while
   *  o: { on, end: false to leave the turn open, words: 2 at a time, fps } */
  async turn(script, o = {}) {
    const emit = (e) => this.eval((e) => {
      const n = window.__jlTurns.now
      if (e.type === 'delta') n.text += e.text
      n.onEvent(e.type === 'finished' ? { ...e, messageId: n.messageId } : e)
    }, e)
    await this.page.waitForFunction(() => window.__jlTurns?.now, null, { timeout: 8000 })
    let first = o.on
    for (const s of script) {
      const on = first
      first = undefined
      if (typeof s === 'string') {
        const parts = s.split(/(?<=\s)/)
        const step = o.words ?? 2
        const n = Math.ceil(parts.length / step)
        await this.frames(n, (i) => emit({ type: 'delta', text: parts.slice(i * step, (i + 1) * step).join('') }), { fps: o.fps ?? 14, each: 45, on })
      } else if (s.tool) {
        const callId = `call-${(this.calls = (this.calls ?? 0) + 1)}`
        await emit({ type: 'toolStarted', callId, name: s.tool, arguments: s.args ?? {} })
        await this.wait(220)
        await this.show({ on, fade: 4 })
        this.hold(s.took ?? 0.8)
        // On the page's clock a step takes seconds, or the answer would say
        // "Worked for 0s" over them.
        await this.later(s.clock ?? 4)
        await emit({ type: 'toolFinished', callId, name: s.tool, ok: s.ok ?? true, summary: s.summary ?? '', ...(s.files ? { files: s.files } : {}), ...(s.mailLink ? { mailLink: s.mailLink } : {}) })
        await this.wait(220)
        await this.show({ fade: 4 })
      } else if (s.ask) {
        await emit({ type: 'confirmationRequired', callId: `call-${(this.calls = (this.calls ?? 0) + 1)}`, canPark: true, arguments: {}, ...s.ask })
        await this.wait(350)
        await this.show({ on, fade: 5 })
      } else if (s.hold) this.hold(s.hold)
    }
    if (o.end === false) return
    await this.eval(() => {
      const n = window.__jlTurns.now
      n.keep.push({ ...n.base, id: n.messageId, role: 'assistant', content: n.text, createdAt: new Date().toISOString() })
      n.onEvent({ type: 'finished', messageId: n.messageId })
      n.resolve()
      window.__jlTurns = null
    })
    await this.settle(400)
    await this.show({ fade: 4 })
  }
  /** Take the camera to a target; null is the whole picture. pad: how much
   *  air round it (1 = none). max: the closest it may go. */
  async look(target, o = {}) {
    await this.#sync()
    this.push({ kind: 'cam', rect: target ? await this.rect(target) : null, pad: o.pad ?? 1.12, max: o.max ?? 2, on: o.on, dur: o.dur ?? 28 })
  }
  /** Draw a ring round a target for `for` seconds. */
  async mark(target, o = {}) {
    await this.#sync()
    this.push({ kind: 'mark', rect: await this.rect(target), pad: o.pad ?? 6, on: o.on, for: o.for ?? 1.8 })
  }
  /** A line of words under the window, for what no screen can show. */
  words(text, o = {}) {
    this.push({ kind: 'words', text, on: o.on, for: o.for ?? 2.6 })
  }
  /** Nothing new for some seconds. */
  hold(s) {
    this.push({ kind: 'hold', s })
  }
}

export async function film(id, only) {
  const lesson = (await import(join(ROOT, 'lessons', `${id}.mjs`))).default
  const take = new Take(lesson, only)
  const out = join(take.dir, 'capture.json')
  const before = existsSync(out) ? JSON.parse(readFileSync(out, 'utf8')) : null
  // Written after every beat, so a run that stops on the ninth keeps eight.
  const keep = (skip) => {
    const surfaces = {
      ...before?.surfaces,
      ...Object.fromEntries(Object.entries(take.surfaces).map(([k, s]) => [k, { kind: s.kind, ...(s.touch ? { touch: true } : {}), w: Math.round(s.w * s.dpr), h: Math.round(s.h * s.dpr), dpr: s.dpr }])),
    }
    const beats = lesson.beats.map((b) => take.beats.find((x) => x.id === b.id) ?? (b.id === skip ? null : before?.beats.find((x) => x.id === b.id))).filter(Boolean)
    writeFileSync(out, JSON.stringify({ id, surfaces, beats }, null, 1))
  }
  await take.use('app', lesson.open ?? {})
  await take.wait(lesson.open?.wait ?? 2500)
  if (lesson.stage) await lesson.stage(take)
  for (const b of lesson.beats) {
    take.beat = { id: b.id, events: [] }
    take.n = 0
    take.live = !only || only.includes(b.id)
    if (take.live) rmSync(join(take.dir, b.id), { recursive: true, force: true })
    const t0 = Date.now()
    try {
      if (b.film) await b.film(take)
    } catch (e) {
      const shot = join(take.dir, `FAILED-${b.id}.jpg`)
      mkdirSync(take.dir, { recursive: true })
      await take.page.screenshot({ path: shot, type: 'jpeg', quality: 80 }).catch(() => {})
      if (take.live) keep(b.id)
      throw new Error(`beat "${b.id}": ${e.message}\n  see ${shot}`)
    }
    take.beats.push(take.live ? take.beat : (before?.beats.find((x) => x.id === b.id) ?? take.beat))
    if (take.live) keep()
    console.log(`  ${b.id}: ${take.beat.events.length} events, ${((Date.now() - t0) / 1000).toFixed(1)} s`)
  }
  keep()
  for (const [k, s] of Object.entries(take.surfaces)) if (s.errors?.length) console.log(`  page errors in ${k}:`, [...new Set(s.errors)].slice(0, 4))
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [id, ...rest] = process.argv.slice(2)
  const only = rest.find((a) => a.startsWith('--only='))?.slice(7).split(',')
  try {
    await film(id, only)
  } catch (e) {
    console.error(String(e.message ?? e))
    process.exitCode = 1
  }
  await done()
}
