#!/usr/bin/env node
// Puts the videos on the site: writes the parts of learn/index.html and
// index.html that stand between `<!-- learn:NAME -->` and `<!-- /learn:NAME -->`,
// and leaves everything else in them alone. The preview card's symbols
// (_build/og-card.html) are put there too.
//
//   node site/_build/learn.mjs                 from launch/video/lessons/index.json
//   node site/_build/learn.mjs <index.json>    from another list
//   node site/_build/learn.mjs --check         only say whether they are up to date
//
// The list is written by `node scripts/lessons.mjs data` in launch/video, from
// the videos themselves, so a title, a chapter or a word said is never typed
// here. The symbols are the app's own drawings (ui/src/lib/symbols.ts), which
// is also where the home page's list of apps gets them. Node 24, nothing to
// install. The output is committed; the same list gives the same bytes.

import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, relative } from 'node:path'

const SITE = join(import.meta.dirname, '..')
const REPO = join(SITE, '..')
const args = process.argv.slice(2)
const check = args.includes('--check')
const from = args.find((a) => !a.startsWith('--')) ?? join(REPO, 'launch/video/lessons/index.json')

/** The ones the home page shows, in this order. */
const ON_HOME = ['first-day', 'mail', 'planning', 'meetings', 'files', 'assistant']
/** The apps in the home page's list, by symbol, and the color of each: --app-*
 *  in ui/src/styles/theme.css. */
const HUES = { compass: 264, mail: 244, calendar: 343, check: 148, note: 220, notebook: 313, book: 298, rss: 328, folder: 128, 'heart-pulse': 10, wallet: 172, hourglass: 196, flashcards: 160 }
const APPS = Object.keys(HUES)
/** The day on the calendar's symbol. The app shows today's. */
const DAY = '7'

/** The launch film, which is not a lesson and has files of its own. Its length
 *  and what is in it are typed here and in index.html (figure#film and the
 *  button beside the download): change them when the film is cut again. */
const FILM = {
  id: 'film',
  title: 'The launch film',
  promise: 'A week with Sam, an illustrator in Lisbon, on every screen they have.',
  about: 'Jatayu plans their week, answers questions about a podcast on the phone, a web page in the browser and a novel on the iPad, goes through a workout with them, answers from its own keyboard in another app, remembers what to raise in a meeting, and calls them on a walk.',
  hue: 264,
  seconds: 204,
  chapters: [],
  transcript: [],
  base: '../assets/film/jatayu-film',
  poster: '../assets/film/poster.jpg',
}

if (!existsSync(from)) {
  console.error(`${relative(process.cwd(), from)} is not there. Write it first: (cd launch/video && node scripts/lessons.mjs data)`)
  process.exit(1)
}
const videos = JSON.parse(readFileSync(from, 'utf8'))
const absent = ON_HOME.filter((id) => !videos.some((v) => v.id === id))
if (!videos.length || absent.length) {
  console.error(`${relative(process.cwd(), from)} ${videos.length ? `has no ${absent.join(', ')}, which the home page shows (ON_HOME, above)` : 'is empty'}. Nothing written.`)
  process.exit(1)
}
const { SYMBOLS } = await import(join(REPO, 'ui/src/lib/symbols.ts'))
const { ICONS } = await import(join(REPO, 'ui/src/lib/icons.ts'))

// ---- Small things ----
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
/** 1:55 */
const clock = (s) => `${Math.floor(Math.round(s) / 60)}:${String(Math.round(s) % 60).padStart(2, '0')}`
/** PT1M55S, for <time>. */
const spell = (s) => `PT${Math.floor(Math.round(s) / 60)}M${Math.round(s) % 60}S`
/** "1 minute 55 seconds", read out in place of 1:55. */
const say = (s) => {
  const [m, r] = [Math.floor(Math.round(s) / 60), Math.round(s) % 60]
  return [m && `${m} minute${m === 1 ? '' : 's'}`, r && `${r} second${r === 1 ? '' : 's'}`].filter(Boolean).join(' ')
}
const NUMBERS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve', 'Thirteen', 'Fourteen', 'Fifteen', 'Sixteen', 'Seventeen', 'Eighteen', 'Nineteen', 'Twenty']
const base = (v, up) => v.base ?? `${up}assets/learn/${v.id}`

// ---- Symbols, once to a page, drawn as the app's Symbol.svelte draws them ----
function symbol(name) {
  const art = SYMBOLS[name]
  // A name with no filled form yet is its line icon, as in the app.
  if (!art) {
    if (!ICONS[name]) throw new Error(`no symbol called ${name}`)
    return `<symbol id="s-${name}" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</g></symbol>`
  }
  const lines = (s) => s.replaceAll('class="s"', 'fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"').replace('{day}', DAY)
  const layer = (s, more = '') => (s ? `<g fill="currentColor" stroke="currentColor" stroke-width="0"${more}>${lines(s)}</g>` : '')
  const cut = art.cut ? `<mask id="s-${name}-cut"><rect width="24" height="24" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="0">${lines(art.cut)}</g></mask>` : ''
  return `<symbol id="s-${name}" viewBox="0 0 24 24">${cut}${layer(art.back, ' opacity=".38"')}${layer(art.front, cut && ` mask="url(#s-${name}-cut)"`)}${layer(art.mark)}</symbol>`
}
const sprite = (names) => ['<svg class="sprite" aria-hidden="true" focusable="false">', ...[...new Set(names)].map((n) => `  ${symbol(n)}`), '</svg>']
const use = (name) => `<svg class="sym" viewBox="0 0 24 24" aria-hidden="true"><use href="#s-${name}"/></svg>`
const WING = '<img src="../assets/brand/wing.svg" width="64" height="64" alt="">'
const ICON = {
  play: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.4-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5Z"/></svg>',
  link: `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS.link}</svg>`,
}

// ---- A video in a list, here and on the home page ----
const row = (v, href = `learn/#${v.id}`, more = '') => [
  `<li><a href="${href}" style="--hue:${v.hue}"${more}>`,
  `  ${use(v.symbol)}`,
  `  <div><h3>${esc(v.title)}</h3><p>${esc(v.promise)}</p></div>`,
  `  <time class="time" datetime="${spell(v.seconds)}" aria-label="${say(v.seconds)}">${clock(v.seconds)}</time>`,
  '</a></li>',
]

// ---- The Learn page ----
/** The player as it stands before anything is chosen, which is also the whole
 *  of it without JavaScript: the first video, with the browser's own controls. */
const stage = (v) => [
  `<div class="stage" data-stage style="--hue:${v.hue}">`,
  '  <div class="cover" aria-hidden="true" data-cover>',
  `    <svg class="sym" viewBox="0 0 24 24"><use href="#s-${v.symbol}"/></svg>`,
  `    <strong>${esc(v.title)}</strong>`,
  `    <span>${esc(v.promise)}</span>`,
  '  </div>',
  `  <video controls preload="none" playsinline poster="${base(v, '../')}.jpg" aria-label="${esc(v.title)}" data-video>`,
  `    <source src="${base(v, '../')}.webm" type="video/webm">`,
  `    <source src="${base(v, '../')}.mp4" type="video/mp4">`,
  `    <track kind="captions" src="${base(v, '../')}.vtt" srclang="en" label="English">`,
  '  </video>',
  `  <button class="stage-play" type="button" hidden data-play><span class="btn">${ICON.play}<span data-word>Play</span> <span class="len time" data-length>${clock(v.seconds)}</span></span></button>`,
  '</div>',
]

const lesson = (v, i, all) => {
  const [was, next] = [all[i - 1], all[i + 1]]
  return [
    `<article class="lesson${i ? '' : ' on'}" id="about-${v.id}" aria-labelledby="title-${v.id}" data-lesson="${v.id}" data-files="${base(v, '../')}"${v.poster ? ` data-poster="${v.poster}"` : ''} data-seconds="${v.seconds}" data-said="${say(v.seconds)}" data-promise="${esc(v.promise)}">`,
    // learn/#mail, where no script reads it. With one, an id of that name would
    // scroll the page to the words, past the player.
    '  <div class="lesson-words">',
    `    <noscript><span id="${v.id}"></span></noscript>`,
    `    <h2 id="title-${v.id}" tabindex="-1">${esc(v.title)}</h2>`,
    `    <p class="read">${esc(v.about)}</p>`,
    '    <p class="lesson-do">',
    ...(was ? [`      <a class="btn" href="${base(was, '../')}.mp4" data-to="${was.id}" aria-label="Previous: ${esc(was.title)}">Previous</a>`] : []),
    ...(next ? [`      <a class="btn" href="${base(next, '../')}.mp4" data-to="${next.id}">Next: ${esc(next.title)}</a>`] : []),
    '      <button class="btn bare" type="button" aria-pressed="false" hidden data-captions>Captions</button>',
    `      <button class="btn bare" type="button" hidden data-copy>${ICON.link}<span>Copy link</span></button>`,
    '    </p>',
    '  </div>',
    ...(v.chapters.length
      ? [
          '  <div class="chapters">',
          '    <h3>Chapters</h3>',
          '    <ol>',
          ...v.chapters.map((c) => `      <li><a href="${base(v, '../')}.mp4#t=${c.at}" data-at="${c.at}"><span class="time">${clock(c.at)}</span> ${esc(c.title)}</a></li>`),
          '    </ol>',
          '  </div>',
        ]
      : []),
    ...(v.transcript.length
      ? ['  <details class="fold">', '    <summary>Transcript</summary>', '    <div class="in">', ...v.transcript.map((p) => `      <p class="read">${esc(p)}</p>`), '    </div>', '  </details>']
      : []),
    '</article>',
  ]
}

/** The page's list of contents: a group's name, what is in it and how long it
 *  takes on the left, its videos on the right in the same rows as at home. */
const groups = (list) => {
  const names = [...new Set(list.map((v) => v.group))]
  return names.flatMap((name, i) => {
    const mine = list.filter((v) => v.group === name)
    const minutes = Math.round(mine.reduce((n, v) => n + v.seconds, 0) / 60)
    return [
      `<section class="group" aria-labelledby="group-${i + 1}">`,
      '  <div>',
      `    <h2 class="h3" id="group-${i + 1}">${esc(name)}</h2>`,
      `    <p class="small">${mine.length} video${mine.length === 1 ? '' : 's'}, ${minutes} minute${minutes === 1 ? '' : 's'}</p>`,
      '  </div>',
      '  <ul class="shelf" role="list">',
      ...mine.flatMap((v) => row(v, `${base(v, '../')}.mp4`, ` data-to="${v.id}"`)).map((l) => `    ${l}`),
      '  </ul>',
      '</section>',
    ]
  })
}
/** The film stands apart, under the list: a dark plate with its own picture. */
const film = (v) => [
  '<section class="group" aria-labelledby="group-film">',
  '  <div>',
  `    <h2 class="h3" id="group-film">${esc(v.title)}</h2>`,
  `    <p class="small">${esc(v.promise)}</p>`,
  '  </div>',
  `  <a class="reel" href="${v.base}.mp4" style="--hue:${v.hue}" data-to="${v.id}" aria-label="${esc(v.title)}, ${say(v.seconds)}">`,
  `    <span class="reel-face" data-reel="${v.poster}">${WING}</span>`,
  `    <span class="btn">${ICON.play}<span class="time">${clock(v.seconds)}</span></span>`,
  '  </a>',
  '</section>',
]

// ---- Into the pages ----
function fill(file, blocks) {
  const path = join(SITE, file)
  const was = readFileSync(path, 'utf8')
  let now = was
  for (const [name, content] of Object.entries(blocks)) {
    const [open, close] = [`<!-- learn:${name} -->`, `<!-- /learn:${name} -->`]
    const [a, b] = [now.indexOf(open), now.indexOf(close)]
    if (a < 0 || b < a) throw new Error(`${file} has lost its ${open} … ${close}`)
    // A list of lines stands under the marker, as far in as it is; a word stays in its line.
    const pad = now.slice(now.lastIndexOf('\n', a) + 1, a)
    const body = Array.isArray(content) ? `\n${content.map((l) => pad + l).join('\n')}\n${pad}` : content
    now = now.slice(0, a + open.length) + body + now.slice(b)
  }
  if (now === was) return console.log(`site/${file}: up to date`)
  if (check) {
    console.log(`site/${file}: out of date, run node site/_build/learn.mjs`)
    process.exitCode = 1
    return
  }
  writeFileSync(path, now)
  console.log(`site/${file}: written`)
}

const all = [...videos, FILM]
const count = NUMBERS[videos.length] ?? String(videos.length)
const home = ON_HOME.map((id) => videos.find((v) => v.id === id))
fill('learn/index.html', {
  symbols: sprite(videos.map((v) => v.symbol)),
  count,
  stage: stage(videos[0]),
  lessons: all.flatMap(lesson),
  videos: [...groups(videos), ...film(FILM)],
})
fill('index.html', {
  symbols: sprite([...APPS, ...home.map((v) => v.symbol)]),
  count,
  all: `all ${videos.length}`,
  videos: home.flatMap((v) => row(v)),
})
fill('_build/og-card.html', {
  symbols: sprite(APPS),
  apps: APPS.map((name) => `<svg viewBox="0 0 24 24" style="--h:${HUES[name]}"><use href="#s-${name}"/></svg>`),
})
const minutes = Math.round(videos.reduce((n, v) => n + v.seconds, 0) / 60)
console.log(`${videos.length} videos, ${minutes} minutes, from ${relative(process.cwd(), from)}`)
