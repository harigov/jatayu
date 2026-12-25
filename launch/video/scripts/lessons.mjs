#!/usr/bin/env node
// The lessons, from words to files. Run from launch/video/.
//
//   node scripts/lessons.mjs script  mail ...   what is said, for lesson-audio.py; counts and checks it
//   python3 scripts/lesson-audio.py  mail ...   the voice, and when each word is said
//   node capture/lesson.mjs          mail       the pictures
//   node scripts/lessons.mjs compile mail ...   put them together (says what is late or too long)
//   node scripts/lessons.mjs sheet   mail ...   contact sheets of the finished frames, out/lessons/<id>-N.jpg
//   node scripts/lessons.mjs render  mail ...   out/lessons/<id>.mp4, and <id>.made.json: what it says and shows
//   node scripts/lessons.mjs encode  mail ...   out/web/learn/: mp4, webm, vtt, poster
//   node scripts/lessons.mjs data               lessons/index.json for the website, and ui/src/lib/help/videos.json for the app
//
// encode and data go by the film as it was rendered, not by a script changed since: data
// writes nothing while a lesson has no film, unless --partial says to leave it out.
// No ids means every lesson in lessons/order.json.

import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { build } from 'esbuild'
import { compile, FPS, vtt } from './lesson-timeline.mjs'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const [cmd, ...rest] = process.argv.slice(2)
const flags = Object.fromEntries(rest.filter((a) => a.startsWith('--')).map((a) => a.slice(2).split('=')))
const order = JSON.parse(readFileSync(join(ROOT, 'lessons/order.json'), 'utf8'))
const ids = rest.filter((a) => !a.startsWith('--'))
const wanted = ids.length ? ids : order.map((o) => o.id).filter((id) => existsSync(join(ROOT, 'lessons', `${id}.mjs`)))
const load = async (id) => (await import(pathToFileURL(join(ROOT, 'lessons', `${id}.mjs`)).href)).default
const json = (p) => JSON.parse(readFileSync(p, 'utf8'))
const stop = (why) => {
  console.error(why)
  process.exit(1)
}
mkdirSync(join(ROOT, 'out/lessons'), { recursive: true })

/** How a word is read where that is not how it is written. The caption keeps
 *  the written one. */
const READ = [
  [/^Ctrl\+(.+?)([.,;:?!]*)$/, (_, k, p) => `Control ${k === '\\' ? 'backslash' : k === '.' ? 'period' : k.replaceAll('+', ' ')}${p}`],
  [/^(\d+)\/10([.,;:?!”]*)$/, '$1 out of 10$2'],
  [/^([“"(]?)#(\w+)/, '$1hash $2'],
  [/^&$/, 'and'],
]
const readOf = (word, own) => {
  const key = word.replace(/[.,;:?!”"]+$/, '')
  if (own?.[key]) return word.replace(key, own[key])
  for (const [re, to] of READ) if (re.test(word)) return word.replace(re, to)
  return word
}

/** The app's own drawing of each app, and its place on the colour wheel. */
async function symbols() {
  const out = join(ROOT, `out/.symbols-${process.pid}.mjs`)
  await build({ entryPoints: [join(ROOT, '../../ui/src/lib/symbols.ts')], bundle: true, format: 'esm', platform: 'node', outfile: out, logLevel: 'silent' })
  const css = readFileSync(join(ROOT, '../../ui/src/styles/theme.css'), 'utf8')
  const hue = Object.fromEntries([...css.matchAll(/--app-(\w+): oklch\(var\(--app-lightness\) var\(--app-chroma\) (\d+)\)/g)].map((m) => [m[1], +m[2]]))
  const { SYMBOLS } = await import(pathToFileURL(out).href)
  rmSync(out)
  return { SYMBOLS, hue }
}

async function script() {
  for (const id of wanted) {
    const l = await load(id)
    const beats = l.beats.map((b) => ({ id: b.id, ...(b.quotes ? { quotes: b.quotes } : {}), tokens: b.say.trim().split(/\s+/).map((w) => ({ word: w, read: readOf(w, l.read) })) }))
    writeFileSync(join(ROOT, 'out/lessons', `${id}.script.json`), JSON.stringify({ id, beats }, null, 1))
    const words = beats.reduce((n, b) => n + b.tokens.length, 0)
    const bad = l.beats.flatMap((b) => [...b.say.matchAll(/ — |--|!(?=\s|$)|'|"|\b(simply|just|easily|please|successfully)\b/gi)].map((m) => `${b.id}: ${JSON.stringify(m[0])}`))
    console.log(`${id}: ${l.beats.length} beats, ${words} words, about ${Math.round(words / 2.55 + l.beats.length * 0.75 + 4)} s${bad.length ? `\n  not how Jatayu speaks: ${bad.join(', ')}` : ''}`)
  }
}

/** When each word is said: from the recording, or for a beat not recorded yet
 *  (or whose words have changed since) a close guess, so a lesson can be
 *  looked at, silent, before its voice is paid for. */
function voiceOf(l) {
  const file = join(ROOT, 'lessons/audio', `${l.id}.json`)
  const real = existsSync(file) ? json(file).beats : {}
  const drafts = []
  const beats = Object.fromEntries(l.beats.map((b) => {
    const said = b.say.trim().split(/\s+/)
    const have = real[b.id]
    if (have && have.words.map((w) => w.word).join(' ') === said.join(' ')) return [b.id, have]
    drafts.push(b.id)
    let t = 0.03
    const words = said.map((word) => {
      const start = t
      const end = start + 0.05 + 0.062 * readOf(word, l.read).replace(/\W/g, '').length
      t = end + (/[.?!:]["”’]?$/.test(word) ? 0.42 : /[,;]$/.test(word) ? 0.2 : 0)
      return { word, start, end }
    })
    return [b.id, { duration: words.at(-1).end + 0.05, words, draft: true }]
  }))
  return { beats, drafts }
}

async function timeline(id, sy) {
  const l = await load(id)
  const voice = voiceOf(l)
  const { timeline: T, warnings } = compile(l, voice, json(join(ROOT, 'public/lessons', id, 'capture.json')))
  if (voice.drafts.length) {
    T.vo = T.vo.filter((v) => !voice.drafts.some((d) => v.src.endsWith(`/${d}.wav`)))
    console.log(`${id}: no voice yet for ${voice.drafts.join(', ')}: timed by a guess`)
  }
  T.symbol = sy.SYMBOLS[l.symbol]
  T.hue = l.hue ?? sy.hue[l.app] ?? 264
  writeFileSync(join(ROOT, 'public/lessons', id, 'timeline.json'), JSON.stringify(T))
  return { T, warnings, l }
}

let bundled
async function serve() {
  const { bundle } = await import('@remotion/bundler')
  bundled ??= await bundle({ entryPoint: join(ROOT, 'src/lesson/index.tsx'), symlinkPublicDir: true, onProgress: () => {} })
  return bundled
}
const composition = async (id) => {
  const { selectComposition } = await import('@remotion/renderer')
  const serveUrl = await serve()
  return { serveUrl, inputProps: { id }, composition: await selectComposition({ serveUrl, id: 'Lesson', inputProps: { id }, logLevel: 'error' }) }
}

async function sheet() {
  const { renderStill, openBrowser } = await import('@remotion/renderer')
  const sy = await symbols()
  const browser = await openBrowser('chrome', { logLevel: 'error' })
  for (const id of wanted) {
    const { T, warnings } = await timeline(id, sy)
    warnings.forEach((w) => console.log('  !', w))
    const c = await composition(id)
    // Where things have just settled, plus an even spread.
    const at = flags.at
      ? flags.at.split(',').map((s) => Math.round(+s * FPS))
      : [...new Set([24, ...T.layers.map((x) => x.at + 7 + (x.frames ? Math.ceil((x.frames / x.fps) * FPS) - 7 : 0)), ...T.marks.map((m) => m.at + 12), ...T.keys.map((k) => k.at + 14), T.frames - 40])].sort((a, b) => a - b).filter((f, i, all) => i === 0 || f - all[i - 1] > 11)
    const dir = join(ROOT, 'out/lessons/sheet', id)
    // The last run may have made more of them, and an old one passes for new.
    for (const f of readdirSync(join(ROOT, 'out/lessons'))) if (new RegExp(`^${id}-\\d+\\.jpg$`).test(f)) rmSync(join(ROOT, 'out/lessons', f))
    execFileSync('rm', ['-rf', dir])
    mkdirSync(dir, { recursive: true })
    const files = []
    const todo = at.filter((f) => f < T.frames).map((frame) => ({ frame, file: join(dir, `${String(frame).padStart(5, '0')}.jpeg`) }))
    files.push(...todo.map((t) => t.file))
    const lanes = Array.from({ length: 4 }, async () => {
      for (let t; (t = todo.shift()); ) await renderStill({ ...c, frame: t.frame, output: t.file, imageFormat: 'jpeg', jpegQuality: 88, puppeteerInstance: browser, logLevel: 'error' })
    })
    await Promise.all(lanes)
    const per = 12
    for (let i = 0; i * per < files.length; i++) {
      const out = join(ROOT, 'out/lessons', `${id}-${i + 1}.jpg`)
      execFileSync('python3', ['-I', join(ROOT, 'scripts/lesson-sheet.py'), out, String(FPS), ...files.slice(i * per, (i + 1) * per)])
      console.log(out)
    }
    console.log(`${id}: ${(T.frames / FPS).toFixed(1)} s, ${at.length} frames looked at`)
  }
  await browser.close({ silent: true })
}

async function render() {
  const { renderMedia } = await import('@remotion/renderer')
  const sy = await symbols()
  for (const id of wanted) {
    const { T, warnings, l } = await timeline(id, sy)
    warnings.forEach((w) => console.log('  !', w))
    const c = await composition(id)
    rmSync(record(id), { force: true })
    const t0 = Date.now()
    await renderMedia({ ...c, codec: 'h264', crf: 15, outputLocation: join(ROOT, 'out/lessons', `${id}.mp4`), concurrency: +(flags.concurrency ?? 6), pixelFormat: 'yuv420p', colorSpace: 'bt709', audioCodec: 'aac', audioBitrate: '256k', jpegQuality: 95, logLevel: 'error', overwrite: true })
    // What this film says and shows, kept beside it. The script may go on
    // changing; what is published about a film is what is in the film.
    const kept = { frames: T.frames, cues: T.cues, chapters: T.chapters, say: l.beats.map((b) => b.say.trim()), drafts: voiceOf(l).drafts }
    // An invisible joiner marks a word that is read in a way of its own.
    writeFileSync(record(id), JSON.stringify(kept).replaceAll('\u2060', ''))
    console.log(`${id}: ${(T.frames / FPS).toFixed(1)} s rendered in ${Math.round((Date.now() - t0) / 1000)} s`)
  }
}

/** The record of a film that can be published: rendered, and with its voice. */
const record = (id) => join(ROOT, 'out/lessons', `${id}.made.json`)
function made(id) {
  if (!existsSync(record(id)) || !existsSync(join(ROOT, 'out/lessons', `${id}.mp4`))) return { why: 'not rendered yet' }
  const m = json(record(id))
  return m.drafts.length ? { why: `rendered without a voice for ${m.drafts.join(', ')}` } : m
}

const ff = (argv) => execFileSync('ffmpeg', ['-v', 'error', '-y', ...argv], { stdio: 'inherit' })
async function encode() {
  const dir = join(ROOT, 'out/web/learn')
  mkdirSync(dir, { recursive: true })
  for (const id of wanted) {
    const m = join(ROOT, 'out/lessons', `${id}.mp4`)
    const T = made(id)
    if (T.why) stop(`${id}: ${T.why}`)
    ff(['-i', m, '-c:v', 'libx264', '-preset', 'slow', '-crf', '22', '-profile:v', 'high', '-pix_fmt', 'yuv420p', '-g', '60', '-movflags', '+faststart', '-c:a', 'aac', '-b:a', '128k', join(dir, `${id}.mp4`)])
    ff(['-i', m, '-c:v', 'libvpx-vp9', '-b:v', '0', '-crf', '34', '-row-mt', '1', '-tile-columns', '2', '-threads', '8', '-deadline', 'good', '-cpu-used', '4', '-g', '120', '-c:a', 'libopus', '-b:a', '96k', join(dir, `${id}.webm`)])
    writeFileSync(join(dir, `${id}.vtt`), vtt(T.cues))
    // The title card, which is up for the first second and a half.
    ff(['-ss', '1.1', '-i', m, '-frames:v', '1', '-vf', 'scale=1280:-2', '-q:v', '4', join(dir, `${id}.jpg`)])
    const size = (f) => (Number(execFileSync('stat', ['-c', '%s', join(dir, f)]).toString()) / 1e6).toFixed(1)
    console.log(`${id}: mp4 ${size(`${id}.mp4`)} MB, webm ${size(`${id}.webm`)} MB`)
  }
}

async function data() {
  const sy = await symbols()
  const list = []
  const missing = []
  for (const o of order) {
    const T = made(o.id)
    if (T.why) {
      missing.push(`${o.id}: ${T.why}`)
      continue
    }
    const l = await load(o.id)
    list.push({ id: o.id, group: o.group, title: l.title, promise: l.promise, about: l.about, app: l.app, symbol: l.symbol, hue: l.hue ?? sy.hue[l.app] ?? 264, help: l.help, seconds: Math.round(T.frames / FPS), chapters: T.chapters.map((c) => ({ at: Math.round((c.at / FPS) * 10) / 10, title: c.title })), transcript: T.say })
  }
  // A list with a hole in it would take a video off the website and out of
  // the app, so it is only written when somebody says that is what they want.
  if (missing.length) {
    console.log(missing.join('\n'))
    if (!('partial' in flags)) stop('Nothing written. Render these, or pass --partial to leave them out.')
  }
  writeFileSync(join(ROOT, 'lessons/index.json'), JSON.stringify(list, null, 2) + '\n')
  // The app's own list says only what it draws.
  const small = list.map(({ about, hue, transcript, ...l }) => l)
  const file = join(ROOT, '../../ui/src/lib/help/videos.json')
  writeFileSync(file, JSON.stringify(small, null, 2) + '\n')
  execFileSync('npx', ['prettier', '--write', '--log-level', 'warn', file], { cwd: join(ROOT, '../../ui') })
  console.log(`lessons/index.json: ${list.length} lessons, ${Math.round(list.reduce((n, l) => n + l.seconds, 0) / 60)} minutes`)
}

const run = { script, sheet, render, encode, data, compile: async () => {
  const sy = await symbols()
  for (const id of wanted) {
    const { T, warnings } = await timeline(id, sy)
    console.log(`${id}: ${(T.frames / FPS).toFixed(1)} s, ${T.layers.length} pictures`)
    warnings.forEach((w) => console.log('  !', w))
  }
} }[cmd]
if (!run) throw new Error('script | compile | sheet | render | encode | data')
try {
  await run()
} finally {
  // The bundle is a folder of its own in the temporary directory, every time.
  if (bundled) rmSync(bundled, { recursive: true, force: true })
}
