// Puts what a lesson filmed on the words of its narration: from
// `lessons/<id>.mjs` (the words), `lessons/audio/<id>.json` (when each word is
// said) and `public/lessons/<id>/capture.json` (what happened on screen) to
// one flat list of what is shown at which frame, `timeline.json`, which is
// all `src/lesson/Lesson.tsx` reads.

export const FPS = 30
const TITLE = 62 // frames the title card stands before the window is up
const FIRST = 14 // the first word, over the title card
const LEAD = 7 // between one beat's picture and its first word
const TAIL = 9 // after its last word
const GLIDE = 18 // the pointer's way to what it presses

const sec = (s) => Math.round(s * FPS)
export const bare = (w) => w.toLowerCase().replace(/’/g, "'").replace(/^[^a-z0-9#@~!]+|[^a-z0-9]+$/g, '')

/** The frame, from the beat's first word, that an `on` names. */
function anchor(on, vo, where) {
  if (on === undefined) return null
  if (typeof on === 'number') return sec(on)
  if (on === 'end') return sec(vo.duration)
  let [, word, end, nth] = /^(.*?)(>)?(?:#(\d+))?$/.exec(on)
  if (word.endsWith('>')) [word, end] = [word.slice(0, -1), '>']
  const found = vo.words.filter((w) => bare(w.word) === bare(word))
  const w = found[(nth ? +nth : 1) - 1]
  if (!w) throw new Error(`${where}: "${on}" is not said. The words: ${vo.words.map((x) => bare(x.word)).join(' ')}`)
  return sec(end ? w.end : w.start)
}

/** Lines of captions, 74 characters at most: a whole sentence where it fits,
 *  even parts of one where it does not, broken after a comma if that comes
 *  near, and never a word or two standing alone. */
const LINE = 74
const lengthOf = (run) => run.reduce((n, w) => n + w.word.length + 1, -1)
function parts(run) {
  if (lengthOf(run) <= LINE) return [run]
  const aim = lengthOf(run) / Math.ceil(lengthOf(run) / LINE)
  // The cheapest way to break everything from word i on.
  const best = Array(run.length + 1).fill(null)
  best[run.length] = { cost: 0, ends: [] }
  for (let i = run.length - 1; i >= 0; i--) {
    for (let j = i + 1; j <= run.length && lengthOf(run.slice(i, j)) <= LINE; j++) {
      if (!best[j]) continue
      const last = run[j - 1].word
      const cost = (lengthOf(run.slice(i, j)) - aim) ** 2 + (j === run.length || /[,;:]$/.test(last) ? 0 : 260) + best[j].cost
      if (!best[i] || cost < best[i].cost) best[i] = { cost, ends: [j, ...best[j].ends] }
    }
  }
  return best[0].ends.map((end, k, ends) => run.slice(k ? ends[k - 1] : 0, end))
}
function cues(words, at) {
  const lines = []
  let run = []
  words.forEach((w, i) => {
    run.push(w)
    if (/[.?!]["”’]?$/.test(w.word) || i === words.length - 1) {
      lines.push(...parts(run))
      run = []
    }
  })
  // A very short sentence goes with the one before it, or else the one after;
  // a question goes with its answer.
  for (let i = 0; i < lines.length; i++) {
    if (lengthOf(lines[i]) >= 20) continue
    const near = /[?]/.test(lines[i].at(-1).word) ? [i + 1, i - 1] : [i - 1, i + 1]
    const with_ = near.find((k) => lines[k] && lengthOf([...lines[k], ...lines[i]]) <= LINE)
    if (with_ === undefined) continue
    const from = Math.min(i, with_)
    lines.splice(from, 2, [...lines[from], ...lines[from + 1]])
    i = from - 1
  }
  const out = lines.map((l) => ({ from: at / FPS + l[0].start, to: at / FPS + l.at(-1).end, text: l.map((w) => w.word).join(' ') }))
  for (let i = 0; i < out.length; i++) {
    const next = out[i + 1]
    out[i].to = Math.min(out[i].to + 0.35, next ? next.from - 0.02 : Infinity)
  }
  return out
}

export function compile(lesson, voice, capture) {
  const warnings = []
  const say = (m) => warnings.push(`${lesson.id}: ${m}`)
  const T = { id: lesson.id, fps: FPS, title: lesson.title, promise: lesson.promise, app: lesson.app, vo: [], layers: [], cams: {}, cursors: {}, marks: [], keys: [], words: [], switches: [], chapters: [], sfx: [], cues: [], recap: null, surfaces: capture.surfaces }
  for (const s of Object.keys(capture.surfaces)) {
    T.cams[s] = []
    T.cursors[s] = []
  }
  let voAt = FIRST
  let showing = null
  let camEnd = 0
  const lastCam = {}
  const lastCur = {}

  lesson.beats.forEach((b, bi) => {
    const vo = voice.beats[b.id]
    if (!vo) throw new Error(`${lesson.id}: beat "${b.id}" has no voice yet; run lesson-audio.py`)
    const beat = capture.beats.find((x) => x.id === b.id) ?? { events: [] }
    if (b.recap) {
      // The window leaves and what to remember is said over a card.
      const from = Math.max(0, voAt - 6)
      T.recap = { at: from, lines: b.recap.map((r) => ({ text: r.text, at: voAt + (anchor(r.on, vo, `${lesson.id}/${b.id}`) ?? 0) })), next: b.next ?? null }
    }
    T.vo.push({ src: `lessons/${lesson.id}/vo/${b.id}.wav`, at: voAt, frames: sec(vo.duration) + 2 })
    if (b.chapter) T.chapters.push({ at: bi === 0 ? 0 : Math.max(0, voAt - LEAD), title: b.chapter })
    T.cues.push(...cues(vo.words, voAt))

    let cur = bi === 0 ? TITLE - 12 : voAt - LEAD
    const marks0 = T.marks.length
    const words0 = T.words.length
    const at = (e, need = 0) => {
      const a = anchor(e.on, vo, `${lesson.id}/${b.id}`)
      const t = a === null ? cur + 9 : voAt + a
      const got = Math.max(t, cur + need)
      if (a !== null && got - t > 15 && !(bi === 0 && got <= TITLE + 8)) say(`${b.id}: ${e.kind} on "${e.on}" is ${((got - t) / FPS).toFixed(1)} s late`)
      return got
    }
    const surface = (e, t) => {
      if (showing === e.surface) return
      T.switches.push({ at: showing === null ? TITLE - 16 : t, surface: e.surface })
      showing = e.surface
    }
    const layer = (e, src, t, fade) => T.layers.push({ surface: e.surface, src, at: t, fade })
    const cursorTo = (e, t, extra = {}) => {
      const list = T.cursors[e.surface]
      const from = lastCur[e.surface]
      if (from && !from.hidden) list.push({ at: Math.max(from.at, t - GLIDE), x: from.x, y: from.y })
      else list.push({ at: t - GLIDE, x: e.x + 190, y: e.y + 150, show: true })
      list.push({ at: t, x: e.x, y: e.y, ...extra })
      lastCur[e.surface] = { at: t, x: e.x, y: e.y }
    }

    for (const e of beat.events) {
      if (e.kind === 'still') {
        const t = at(e)
        surface(e, t)
        layer(e, e.src, t, e.fade)
        cur = t + 3
      } else if (e.kind === 'click') {
        const t = at(e, GLIDE + 2)
        surface(e, t - GLIDE - 2)
        cursorTo(e, t, { click: true })
        layer(e, e.hover, t - 4, 3)
        layer(e, e.after, t + 3, e.fade)
        T.sfx.push({ src: 'ui_click', at: t, vol: 0.32 })
        cur = t + 8
      } else if (e.kind === 'point') {
        const t = at(e, GLIDE)
        surface(e, t - GLIDE)
        cursorTo(e, t)
        layer(e, e.after, t - 2, 3)
        cur = t + 3
      } else if (e.kind === 'hide') {
        const t = at(e)
        const from = lastCur[e.surface]
        if (from && !from.hidden) {
          T.cursors[e.surface].push({ at: Math.max(from.at, t), x: from.x, y: from.y, hide: true })
          lastCur[e.surface] = { ...from, at: Math.max(from.at, t), hidden: true }
        }
      } else if (e.kind === 'key') {
        const t = at(e)
        surface(e, t)
        T.keys.push({ at: t, keys: e.keys, label: e.label ?? null })
        layer(e, e.after, t + 4, e.fade)
        T.sfx.push({ src: 'ui_tap', at: t, vol: 0.5 })
        cur = t + 10
      } else if (e.kind === 'seq') {
        const t = at(e)
        surface(e, t)
        const len = Math.ceil((e.frames / e.fps) * FPS)
        T.layers.push({ surface: e.surface, dir: e.dir, frames: e.frames, fps: e.fps, at: t, fade: 2 })
        for (const c of e.cursor ?? []) {
          const ct = t + Math.round((c.i / e.fps) * FPS)
          T.cursors[e.surface].push({ at: ct, x: c.x, y: c.y, line: true, down: true })
          lastCur[e.surface] = { at: ct, x: c.x, y: c.y }
        }
        if (e.sound === 'type') T.sfx.push({ src: 'key_typing', at: t, vol: 0.28, frames: len })
        cur = t + len
      } else if (e.kind === 'cam') {
        const t = Math.max(at(e) - 4, camEnd)
        surface(e, t)
        const list = T.cams[e.surface]
        // A surface is first seen whole.
        list.push({ ...(lastCam[e.surface] ?? { rect: null, pad: 1, max: 1 }), at: t })
        const key = { at: t + e.dur, rect: e.rect, pad: e.pad, max: e.max }
        list.push(key)
        lastCam[e.surface] = key
        camEnd = t + e.dur
      } else if (e.kind === 'mark') {
        const t = at(e)
        T.marks.push({ surface: e.surface, at: t, until: t + sec(e.for), rect: e.rect, pad: e.pad })
        cur = Math.max(cur, t)
      } else if (e.kind === 'words') {
        const t = at(e)
        T.words.push({ at: t, until: t + sec(e.for), text: e.text })
      } else if (e.kind === 'hold') cur += sec(e.s)
    }
    const voEnd = voAt + sec(vo.duration)
    const end = Math.max(voEnd + TAIL + sec(b.pause ?? 0), cur + 10)
    // A ring or a caption is about what is being said: it leaves with its beat.
    for (const x of [...T.marks.slice(marks0), ...T.words.slice(words0)]) x.until = Math.max(x.at + 12, Math.min(x.until, end))
    if (end - voEnd > 48 && !b.pause) say(`${b.id}: ${((end - voEnd) / FPS).toFixed(1)} s of silence after its last word`)
    voAt = end + LEAD
  })
  T.frames = voAt + (T.recap ? 62 : 24)
  // Pictures are in order on each surface, and a surface that is come back to
  // shows what it last showed.
  T.layers.sort((a, b) => a.at - b.at)
  for (const l of T.cursors ? Object.values(T.cursors) : []) l.sort((a, b) => a.at - b.at)
  return { timeline: T, warnings }
}

const stamp = (s) => {
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${(s % 60).toFixed(3).padStart(6, '0')}`
}
export const vtt = (list) => ['WEBVTT', '', ...list.flatMap((c, i) => [String(i + 1), `${stamp(c.from)} --> ${stamp(c.to)}`, c.text, ''])].join('\n')
