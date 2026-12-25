// What the lesson on the browser (lessons/browser.mjs) stages: a browser with
// Jatayu's own extension in it, beside two invented websites.
//
// The extension is the repository's, file for file (extensions/browser): its
// menu, its side panel, its options page, and the code that reads a page,
// judges what may be done in it, and does it. Two things stand in for what is
// not here. `chrome` is a small one of our own, whose one tab is a frame on
// this page; and the app's replies are written by the lesson. So a card that
// comes up is one the extension decided to put up, in its own words.
//
//   const b = await openBrowser()                then t.use('browser', b.surface)
//   await b.go('https://harbourreview.example/…')
//   await b.menu(true)                           the extension's menu, under its button
//   await b.panel(true)                          the assistant beside the page
//   await b.emit({ type: 'delta', text: '…' })   one line of the app's reply
//   await b.call('tab_click', { element: b.ref('Choose a day') })

import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { browser, FILM_CSS, settle } from '../lib.mjs'
import { BASE, NOW } from '../world.mjs'

const EXTENSION = join(dirname(fileURLToPath(import.meta.url)), '../../../../extensions/browser')
/** Smaller than the app's window, so the page, the panel beside it and what
 *  is typed at the foot of it can all be read in one picture. */
const W = 1088
const H = 680
/** The tabs and the address, over the page. */
const TOP = 80
const DPR = 2880 / W

export const ARTICLE = 'https://harbourreview.example/craft/blue-tiles'
export const CLASS = 'https://tresandorinhas.example/paint-a-tile'
export const TITLE = 'How a wall of blue tiles is painted'

// ── the tiles ─────────────────────────────────────────────────────────────

const INK = '#27498f'
const WASH = '#8fa9da'
const MILK = '#f4f2ec'

/** One painted tile, 100 by 100, that meets its neighbors at the corners. */
const PAINTED = `
  <rect width="100" height="100" fill="${MILK}"/>
  ${[0, 90, 180, 270].map((r) => `<g transform="rotate(${r} 50 50)">
    <path d="M0 40A40 40 0 0 0 40 0" fill="none" stroke="${INK}" stroke-width="5"/>
    <path d="M0 27A27 27 0 0 0 27 0L0 0Z" fill="${WASH}"/>
    <path d="M0 15A15 15 0 0 0 15 0L0 0Z" fill="${INK}"/>
    <path d="M50 44C42 34 42 20 50 9C58 20 58 34 50 44Z" fill="${INK}"/>
    <path d="M56 44C62 32 70 27 80 20C75 31 68 39 56 44Z" fill="${WASH}"/>
    <path d="M44 6C47 2 53 2 56 6" fill="none" stroke="${INK}" stroke-width="2.4"/>
  </g>`).join('')}
  <circle cx="50" cy="50" r="7" fill="${MILK}" stroke="${INK}" stroke-width="3"/>`

/** The same tile, pricked through and not painted yet. */
const DOTTED = `
  <rect width="100" height="100" fill="#faf9f6"/>
  ${[0, 90, 180, 270].map((r) => `<g transform="rotate(${r} 50 50)" fill="none" stroke="#9a958b" stroke-width="2.2" stroke-linecap="round" stroke-dasharray="0.1 5.4">
    <path d="M0 40A40 40 0 0 0 40 0"/><path d="M0 27A27 27 0 0 0 27 0"/>
    <path d="M50 44C42 34 42 20 50 9C58 20 58 34 50 44Z"/>
  </g>`).join('')}`

const wall = (cols, rows, bare = () => false) => `
<svg viewBox="0 0 ${cols * 100} ${rows * 100}" preserveAspectRatio="xMidYMid slice" style="display:block;width:100%;height:100%">
  <defs><g id="p">${PAINTED}</g><g id="d">${DOTTED}</g></defs>
  ${Array.from({ length: cols * rows }, (_, i) => {
    const [x, y] = [i % cols, Math.floor(i / cols)]
    // No two are glazed alike.
    const shade = ((x * 7 + y * 13) % 5) * 0.022
    return `<g transform="translate(${x * 100} ${y * 100})"><use href="#${bare(x, y) ? 'd' : 'p'}"/><rect width="100" height="100" fill="#5d5344" opacity="${shade}"/><rect x=".7" y=".7" width="98.6" height="98.6" fill="none" stroke="#d9d3c5" stroke-width="1.6"/></g>`
  }).join('')}
</svg>`

/** A swallow in flight, about 100 wide. */
const SWALLOW = 'M4 22C20 14 34 16 46 27C52 15 64 5 86 2C74 12 66 23 62 35C70 41 80 50 92 66C80 58 70 54 60 53C64 62 65 72 62 86C58 73 52 62 43 53C32 52 20 46 10 36C20 38 28 38 35 36C27 28 16 23 4 22Z'

/** The bench it is painted on, for a frame about 400 by 560. A wider frame
 *  sees more of the table on both sides of it. */
const BENCH = `
<svg viewBox="0 0 402 560" style="display:block;width:100%;height:100%;overflow:visible">
  <rect x="-600" y="-600" width="1600" height="1800" fill="#dccdb7"/>
  ${Array.from({ length: 13 }, (_, i) => `<rect x="-600" y="${i * 86 - 240}" width="1600" height="1.6" fill="#cab89d"/>`).join('')}
  ${[[34, 36, 118, -5], [-150, 300, 118, 7], [452, 206, 118, 4]].map(([x, y, w, r]) => `<g transform="translate(${x} ${y}) rotate(${r})"><rect x="5" y="8" width="${w}" height="${w}" rx="4" fill="#6b5a42" opacity=".22"/><rect width="${w}" height="${w}" rx="4" fill="${MILK}"/><g transform="scale(${w / 100})">${PAINTED}</g></g>`).join('')}
  <g transform="translate(290 98)"><ellipse cx="7" cy="12" rx="66" ry="62" fill="#6b5a42" opacity=".22"/><circle r="60" fill="#efe9dd"/><circle r="47" fill="${INK}"/><path d="M-30 -13A34 34 0 0 1 6 -33" fill="none" stroke="#6f8ecb" stroke-width="5" stroke-linecap="round"/></g>
  <g transform="translate(48 196) rotate(-3 150 150) scale(.84)">
    <rect x="8" y="14" width="360" height="360" rx="6" fill="#6b5a42" opacity=".26"/>
    <rect width="360" height="360" rx="6" fill="${MILK}"/>
    <rect x="22" y="22" width="316" height="316" fill="none" stroke="${INK}" stroke-width="5"/>
    <rect x="34" y="34" width="292" height="292" fill="none" stroke="${WASH}" stroke-width="2.4"/>
    ${[[22, 22, 0], [338, 22, 90], [338, 338, 180], [22, 338, 270]].map(([x, y, r]) => `<g transform="translate(${x} ${y}) rotate(${r})"><path d="M0 0H58C52 34 34 52 0 58Z" fill="${INK}"/><path d="M0 0H36C32 20 20 32 0 36Z" fill="${WASH}"/></g>`).join('')}
    <g transform="translate(86 92) scale(1.9)"><path d="${SWALLOW}" fill="${INK}"/></g>
    <g transform="translate(226 236) scale(.62) rotate(-18)"><path d="${SWALLOW}" fill="${WASH}"/></g>
  </g>
  <g transform="translate(70 527) rotate(-3)"><rect x="66" y="3" width="240" height="13" rx="6" fill="#6b5a42" opacity=".22"/><rect x="66" y="-6" width="236" height="12" rx="6" fill="#7c5a36"/><rect x="38" y="-8" width="32" height="16" rx="2" fill="#b9b4a8"/><path d="M40 -8C16 -8 8 -4 -8 0C8 4 16 8 40 8Z" fill="${INK}"/></g>
</svg>`

// ── the two websites ──────────────────────────────────────────────────────

// Each site is a frame here and a tab of its own to the extension, so it does
// not know what it is framed in: the ring round a button would be drawn as if
// the browser's bars were part of the page.
const page = (title, css, body, meta = '') => `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${title}</title>${meta}
<script>Object.defineProperty(window, 'frameElement', { value: null })</script>
<link rel="stylesheet" href="/src/styles/fonts.css"><style>
* { box-sizing: border-box; margin: 0; caret-color: transparent } html { scrollbar-width: none } ::selection { background: #bcd0f7 }
body { font: 400 17px/1.55 "Source Sans 3 Variable", "Source Sans 3", sans-serif; color: #24211c; -webkit-font-smoothing: antialiased }
${css}</style></head><body>${body}</body></html>`

const REVIEW = page(TITLE, `
  body { background: #fffefb }
  .mast { height: 56px; display: flex; align-items: center; justify-content: space-between; padding: 0 34px; border-bottom: 1px solid #e4ddcf }
  .mast b { font: 700 25px "Source Sans 3 Variable"; letter-spacing: -.02em; color: #8c3b22 }
  .mast nav { display: flex; gap: 26px; color: #6d675c; font-size: 15.5px } .mast .sub { padding: 7px 16px; border-radius: 4px; background: #8c3b22; color: #fff; font-weight: 600; font-size: 15px }
  .cols { width: 1000px; margin: 0 auto; padding-top: 26px; display: grid; grid-template-columns: 676px 1fr; gap: 54px }
  h1 { font: 700 42px/1.08 "Source Sans 3 Variable"; letter-spacing: -.028em } .stand { margin-top: 12px; font-size: 21px; line-height: 1.4; color: #5f594e }
  .by { margin: 14px 0 20px; font-size: 15.5px; color: #7b7568 } .by b { color: #24211c }
  figure { height: 290px; overflow: hidden; border-radius: 3px } figcaption { margin: 8px 0 26px; font-size: 14.5px; color: #7b7568 }
  article p { margin-bottom: 20px; font-size: 20px; line-height: 1.58 } h2 { margin: 30px 0 12px; font-size: 27px; letter-spacing: -.015em }
  .ad { border: 1px solid #e4ddcf; padding: 20px; margin-bottom: 26px; text-align: center; background: #faf7ef } .ad small { display: block; font-size: 11.5px; letter-spacing: .02em; color: #a19a8c; margin-bottom: 12px }
  .ad i { display: block; height: 132px; margin-bottom: 14px } .ad b { display: block; font-size: 22px; line-height: 1.2 } .ad u { display: inline-block; margin-top: 12px; padding: 7px 18px; background: #24211c; color: #fff; text-decoration: none; font-weight: 600; font-size: 15px }
  .pop { position: fixed; right: 20px; bottom: 18px; width: 316px; padding: 20px 22px 22px; background: #8c3b22; color: #fff; box-shadow: 0 22px 60px rgba(50,30,20,.36) } .pop b { display: block; font-size: 22px; line-height: 1.2; margin-bottom: 8px } .pop span { font-size: 16px; line-height: 1.4; display: block; opacity: .9 }
  .pop em { position: absolute; right: 14px; top: 8px; font: 400 24px/1 sans-serif } .pop div { margin-top: 14px; display: flex } .pop div i { flex: 1; background: #fff; color: #9a9284; font-style: normal; padding: 8px 12px; font-size: 15px } .pop div u { background: #24211c; padding: 8px 14px; text-decoration: none; font-weight: 600; font-size: 15px }
`, `
<header class="mast"><b>The Harbour Review</b><nav><span>Places</span><span>Craft</span><span>Water</span><span>Weekend</span></nav><span class="sub">Subscribe</span></header>
<div class="cols"><article>
  <h1>${TITLE}</h1>
  <p class="stand">Nobody knows if a tile is any good until the kiln opens. A morning with three people who paint them anyway.</p>
  <p class="by">By <b>Helena Prado</b> · December 5, 2026 · 6 minutes</p>
  <figure>${wall(11, 5, (x, y) => x + y > 11 || (x > 8 && y > 1))}</figure><figcaption>The wall at eleven in the morning, with the last corner still in dots.</figcaption>
  <p>It starts on thin paper. Duarte Lemos pricks along every line of the drawing with a needle, lays the sheet over the raw white glaze and taps it with a bag of charcoal dust. When the paper lifts, the drawing is there in dots.</p>
  <p>Then it is one brush, one blue, and no rubbing out. The glaze drinks the paint the moment it lands. A heavy hand comes out of the fire nearly black. A light one comes out the color of milk.</p>
  <p>“You stop looking at the line,” Duarte says. “You look at where the line is going.”</p>
  <h2>If you want to try it</h2>
  <p id="ask">Plenty of studios will teach you in a morning. Before you pay, ask two things. Is firing included? And when does the kiln run? A small studio fires once a month, so a tile painted in December may not come home until January.</p>
  <p>Wear something you do not mind turning blue. It does not wash out, and by the end of the morning you will have stopped minding.</p>
  <h2>The wall, a week later</h2>
  <p>The kiln opened on a Tuesday. Out of two hundred and forty tiles, eleven had cracked and one had come out green. They put the green one in the middle.</p>
  <p style="height: 420px"></p>
</article>
<aside>
  <div class="ad"><small>Advertisement</small><i style="background: linear-gradient(135deg, #f0c26b, #d9763d)"></i><b>Boots for every puddle</b><u>Shop the sale</u></div>
  <div class="ad"><small>Advertisement</small><i style="background: linear-gradient(135deg, #a5c9bd, #4a7d78)"></i><b>Three sketchbooks, two paid for</b><u>See the shelf</u></div>
  <div class="ad"><small>Advertisement</small><i style="background: linear-gradient(135deg, #c8b5dd, #6b5796)"></i><b>A film every evening</b><u>Try a month</u></div>
</aside></div>
<div class="pop"><em>×</em><b>Do not miss the next one</b><span>Our best stories, every Sunday morning.</span><div><i>Your email</i><u>Sign me up</u></div></div>`,
`<meta name="author" content="Helena Prado"><meta property="og:site_name" content="The Harbour Review"><meta property="og:description" content="A morning with three people who paint tiles by hand.">`)

const STUDIO = `
  body { background: #fbfaf6; color: #22304f }
  a { color: inherit }
  .mast { height: 58px; padding: 0 32px; display: flex; align-items: center; gap: 12px; border-bottom: 1px solid #e3ded1 } .mast svg { width: 34px; height: 32px }
  .mast b { font-size: 21px; font-weight: 680; letter-spacing: -.015em; flex: 1 } .mast span { font-size: 15.5px; color: #69728a; margin-left: 18px }
  h1 { font: 700 40px/1.08 "Source Sans 3 Variable"; letter-spacing: -.028em }
  .button { display: block; border: 0; width: 100%; padding: 13px 20px; border-radius: 8px; background: ${INK}; color: #fff; font: 650 18px "Source Sans 3 Variable"; text-align: center; text-decoration: none; cursor: pointer }
  .button:hover { background: #1e3a75 }
`
const MAST = `<header class="mast"><svg viewBox="0 0 96 90"><path d="${SWALLOW}" fill="${INK}"/></svg><b>Três Andorinhas</b><span>Classes</span><span>The studio</span><span>Find us</span></header>`

const TILE_CLASS = page('Paint a tile in a morning', `${STUDIO}
  .cols { padding: 16px 32px 0; display: grid; grid-template-columns: 1fr 322px; gap: 28px }
  h1 { font-size: 35px }
  .pic { height: 494px; border-radius: 10px; overflow: hidden }
  .lead { margin: 10px 0 12px; font-size: 16.5px; line-height: 1.45; color: #4b5672 }
  .price { display: flex; align-items: baseline; gap: 8px; margin-bottom: 8px } .price b { font-size: 32px; letter-spacing: -.02em } .price span { color: #69728a }
  ul { padding-left: 20px; margin-bottom: 16px } li { margin-bottom: 3px }
  .small { margin-top: 14px; font-size: 13.4px; line-height: 1.5; color: #7a8196 }
`, `${MAST}
<div class="cols"><div class="pic">${BENCH}</div><main>
  <h1>Paint a tile in a morning</h1>
  <p class="lead">One brush, one blue, two hours. No drawing needed: we lend you the swallows.</p>
  <p class="price"><b>€34</b><span>a person</span></p>
  <ul><li>Saturdays and Sundays, 10:30 to 12:30</li><li>Eight people at one long table</li><li>Clay, glaze, coffee and cake</li></ul>
  <a class="button" href="/__site/tresandorinhas.example/paint-a-tile/days">Choose a day</a>
  <p class="small" id="small">Firing is €6 a tile, paid on the day. The kiln next runs on January 4, and tiles can be collected from January 8. Free to cancel up to 48 hours before.</p>
</main></div>`)

const field = (id, label, control) => `<label for="${id}">${label}</label>${control}`
/** The form is where the class page has its words, beside the panel: the form
 *  and the card that asks about it fit one close picture. */
const BOOKING = page('Choose a day', `${STUDIO}
  .cols { padding: 16px 32px 0; display: grid; grid-template-columns: 1fr 322px; gap: 28px } .pic { height: 494px; border-radius: 10px; overflow: hidden }
  h1 { font-size: 32px } main > p { color: #4b5672; margin: 4px 0 14px }
  form { display: grid; grid-template-columns: 142px 1fr; gap: 0 14px } form > div { margin-bottom: 14px } .wide { grid-column: 1 / -1 }
  label { display: block; font-weight: 650; font-size: 15.5px; margin-bottom: 5px }
  input, select { width: 100%; height: 44px; padding: 0 13px; border: 1.5px solid #cdc8bb; border-radius: 8px; background: #fff; font: 500 17.5px "Source Sans 3 Variable"; color: #22304f }
  select { appearance: none; background: #fff url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='14' height='9'%3E%3Cpath d='M1 1l6 6 6-6' fill='none' stroke='%2369728a' stroke-width='2'/%3E%3C/svg%3E") no-repeat right 14px center }
  input:focus, select:focus { outline: 3px solid #b9c9ea; outline-offset: 0; border-color: ${INK} }
  .button { margin-top: 6px } .pay { font-size: 14.5px; color: #69728a; text-align: center; margin-top: 10px }
`, `${MAST}
<div class="cols"><div class="pic">${BENCH}</div><main><h1>Choose a day</h1><p>Paint a tile, 10:30 to 12:30.</p>
<form method="post" action="/__site/tresandorinhas.example/paint-a-tile/booked">
  <div class="wide">${field('day', 'Day', `<select id="day" name="day"><option value="">Pick one</option>${['Saturday, December 12', 'Saturday, December 19', 'Sunday, December 20'].map((d) => `<option>${d}</option>`).join('')}</select>`)}</div>
  <div>${field('places', 'Places', `<select id="places" name="places"><option value="">How many?</option>${[1, 2, 3, 4].map((n) => `<option>${n}</option>`).join('')}</select>`)}</div>
  <div>${field('name', 'Your name', '<input id="name" name="name" autocomplete="off">')}</div>
  <div class="wide">${field('email', 'Email', '<input id="email" name="email" type="email" autocomplete="off">')}</div>
  <div class="wide"><button class="button" type="submit">Book these places</button><p class="pay">You pay on the day. We keep your places until then.</p></div>
</form></main></div>`)

const BOOKED = page('See you on the 20th', `${STUDIO}
  main { width: 560px; margin: 0 auto; padding-top: 44px; text-align: center } .t { width: 190px; height: 190px; margin: 0 auto 30px; border-radius: 6px; overflow: hidden; box-shadow: 0 14px 34px rgba(60,50,30,.22) }
  p { font-size: 20px; color: #4b5672; margin-top: 12px }
`, `${MAST}<main><div class="t"><svg viewBox="0 0 120 120" style="display:block;width:100%"><rect width="120" height="120" fill="${MILK}"/><rect x="8" y="8" width="104" height="104" fill="none" stroke="${INK}" stroke-width="2.4"/><g transform="translate(20 22) scale(.84)"><path d="${SWALLOW}" fill="${INK}"/></g></svg></div>
<h1>See you on the 20th</h1><p>Two places, Sunday, December 20, at 10:30.<br>€80 to pay on the day, firing included.</p></main>`)

const SITES = {
  'harbourreview.example/craft/blue-tiles': REVIEW,
  'tresandorinhas.example/paint-a-tile': TILE_CLASS,
  'tresandorinhas.example/paint-a-tile/days': BOOKING,
  'tresandorinhas.example/paint-a-tile/booked': BOOKED,
}
const ICONS = { 'harbourreview.example': ['H', '#8c3b22'], 'tresandorinhas.example': ['T', INK], 'channel.example': ['C', '#b0435a'] }

/** The limit there is in every lesson: a quarter of an hour, three times a day. */
const VIDEO = { id: 'video', name: 'Video', sites: ['channel.example'], apps: [], enabled: true, dailyMinutes: null, sessionMinutes: 15, sessionsPerDay: 3, cooldownMinutes: null, days: [], windowStart: null, windowEnd: null }

// ── what is in Jatayu ─────────────────────────────────────────────────────

const link = (url) => [{ type: 'link', attrs: { href: url } }]
const p = (...content) => ({ type: 'paragraph', content: content.map((c) => (typeof c === 'string' ? { type: 'text', text: c } : c)) })
const words = (html) => html.replace(/<[^>]+>/g, '').trim()
/** The article as "Save as note" keeps it (clip_page in
 *  crates/jatayu-service/src/domains/clip.rs): where it is from, then its own
 *  headings and paragraphs, and nothing that stood round them. */
const FROM = p('Saved from ', { type: 'text', text: 'harbourreview.example', marks: link(ARTICLE) }, ' on 7 December 2026')
const TEXT = [...REVIEW.split('<article>')[1].split('</article>')[0].matchAll(/<(p|h2)( class="stand"| id="ask")?>([\s\S]*?)<\/\1>/g)]
  .map(([, tag, , html]) => (tag === 'p' ? p(words(html)) : { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: words(html) }] }))
const NOTES = {
  page: { id: 'clip-page', title: TITLE, content: [FROM, ...TEXT] },
  part: { id: 'clip-part', title: TITLE, content: [FROM, p(words(/<p id="ask">([^<]*)/.exec(REVIEW)[1]))] },
}

const SHELF = [
  // title, author, where, days ago
  [TITLE, 'Helena Prado', 'The Harbour Review', 0, ARTICLE, 'A morning with three people who paint tiles by hand.'],
  ['Why the last ferry still runs', 'Tomás Valente', 'The Harbour Review', 3],
  ['One drawing a day: hands', 'Ines Marlow', 'The Morning Sketch', 6],
  ['What a night blue is made of', 'Ravi Lindqvist', 'Paper & Pine', 9],
  ['The library that lends out boats', 'Greta Osei', 'The Harbour Review', 13],
  ['How to price a mural', 'Noor Achterberg', 'The Workbench Review', 17],
  ['A winter of storms, drawn from one window', 'Paulo Serrano', 'The Morning Sketch', 22],
]

/** This morning's last two visits are the two pages the lesson reads, so the
 *  list of sites agrees with it, and the limit in Settings is the one the
 *  browser keeps to. */
const VISITS = `
;(() => {
  labels.push(label({ id: 'screen-app-tresandorinhas', key: 'site:tresandorinhas.example', kind: 'site', category: 'screen-cat-reading' }))
  const today = startOfDay(todayIso()).getTime()
  const seen = spans.filter((s) => s.kind === 'site' && s.start >= today).sort((a, b) => a.start - b.start).slice(-2)
  if (seen.length < 2) throw new Error('no visits this morning to stand in for the lesson')
  Object.assign(seen[0], { host: 'harbourreview.example', title: 'How a wall of blue tiles is painted' })
  Object.assign(seen[1], { host: 'tresandorinhas.example', title: 'Paint a tile in a morning' })
  settings.limits = [${JSON.stringify(VIDEO)}]
})();
`

/** Runs in the page, at the end of the demo's own database: an Articles shelf
 *  with a few weeks of reading on it, and a way to add what is clipped. */
const DB = `
;(() => {
  const shelf = articleShelf()
  const when = (days) => new Date(Date.now() - days * 86400000 - 60000).toISOString()
  ;${JSON.stringify(SHELF)}.forEach(([title, creator, publication, days, url, summary], i) => items.push(seedItem({ id: 'art-' + i, kindId: shelf.id, title, creator, summary: summary ?? '', status: i === 2 ? 'active' : 'wishlist', facts: { url: url ?? '', author: creator, publication }, createdAt: when(days), updatedAt: when(days) })))
  window.__jlClip = (n) => notes.unshift({ id: n.id, title: n.title, body: { type: 'doc', content: n.content }, tags: ['web'], pinned: false, purpose: null, origin: 'web', createdAt: when(0), updatedAt: when(0), attachments: [] })
})()
`
/** What the lesson's app opens with. */
export const world = () => ({
  append: { 'mock-db.ts': DB, 'mock-screentime.ts': VISITS },
  // No browser is connected yet, as far as Settings knows.
  answers: { screentime_status: 'async (a, was) => { const s = await was(); s.clients = s.clients.filter((c) => c.collector === "gnome"); return s }' },
})

/** Another of the app's parts. */
export const goTo = async (t, section) => {
  await t.eval(async (s) => {
    ;(await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings()
    await (await window.__jl.mod('/src/lib/state.svelte.ts')).app.goTo(s)
  }, section)
  await t.wait(700)
}
/** The note a save left behind, opened. which: 'page' or 'part'. */
export async function openClip(t, which) {
  await goTo(t, 'notes')
  await t.eval(async (n) => {
    window.__jlClip(n)
    const { notes } = await window.__jl.mod('/src/lib/notes/notes.svelte.ts')
    await notes.refresh()
    await notes.openNote(n.id)
  }, NOTES[which])
  await t.page.mouse.move(300, 24)
  await t.wait(900)
}
/** Where limits are set, with its name in the list in sight. */
export const openLimitSettings = async (t) => {
  await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('screentime', 'limits'))
  await t.page.getByRole('button', { name: 'Add a limit' }).waitFor({ timeout: 20000 })
  await t.eval(() => { document.querySelector('.side-nav').scrollTop = 560 })
  await t.page.mouse.move(300, 24)
  await t.wait(500)
}
export const openBrowserSettings = async (t) => {
  await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('connections', 'browser'))
  await t.page.getByRole('button', { name: 'Get the extension' }).waitFor({ timeout: 20000 })
  // Connections is the last of the list in sight: up to where it can be read.
  await t.eval(() => { document.querySelector('.side-nav').scrollTop = 330 })
  await t.page.mouse.move(300, 24)
  await t.wait(500)
}

// ── the browser ───────────────────────────────────────────────────────────

/** Runs in the browser's own page: its one tab, and the `chrome` its
 *  extension pages are given. */
function shell({ LOCAL, ICONS, VIDEO }) {
  const $ = (s) => document.querySelector(s)
  const site = $('#site')
  // The tab is a frame of this server's. The extension is told the address it
  // stands for, everywhere one is said, and what it answers is turned back.
  const out = (v) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v).replaceAll(LOCAL, 'https://')))
  const back = (v) => JSON.parse(JSON.stringify(v).replaceAll('https://', LOCAL))
  const on = () => { const all = []; return { all, addListener: (f) => all.push(f), removeListener: (f) => all.splice(all.indexOf(f) >>> 0, 1) } }
  const events = { activated: on(), updated: on(), created: on(), changed: on() }
  const tab = { id: 1, windowId: 1, active: true, status: 'complete', url: '', title: '' }
  const store = { config: { endpoint: 'http://127.0.0.1:7399', token: 't', can: ['heartbeats', 'clip'] } }
  const session = {}
  const area = (s) => ({
    get: async (k) => (Array.isArray(k) ? Object.fromEntries(k.map((x) => [x, s[x]])) : { [k]: s[k] }),
    set: async (o) => void Object.assign(s, o),
    remove: async (k) => void delete s[k],
  })
  const limits = () => {
    const J = $('#menu').contentWindow.JatayuLimits ?? $('#blocked')?.contentWindow.JatayuLimits
    return J?.status(VIDEO, J.emptyState(Date.now()), Date.now())
  }
  const answers = {
    status: () => ({ connected: !!store.config.can, can: store.config.can, live: tab.url.includes('/__ext/') ? { reason: 'not-a-site' } : { reason: 'counting', host: new URL(tab.url).hostname }, browser: 'Browser', collector: 'browser', device: 'laptop', queued: 0, queuedToday: 0, keepTitles: true, idleMinutes: 3, loopback: true, lastSent: Date.now() - 9000, version: '1.0.0-alpha.13' }),
    limitsStatus: () => ({ limits: [{ ...VIDEO, ...limits() }] }),
    limitFor: () => ({ status: limits() }),
    saveLink: () => ({ title: tab.title }),
    saveNote: () => ({ title: tab.title }),
    connect: () => ((store.config.can = ['heartbeats', 'clip', 'ask', 'act']), answers.status()),
  }
  const chrome = {
    storage: { local: area(store), session: area(session), onChanged: events.changed },
    runtime: {
      openOptionsPage() {},
      getManifest: () => ({ version: '1.0.0.13', version_name: '1.0.0-alpha.13' }),
      connect: () => ({ onDisconnect: on() }),
      sendMessage: async (m) => ({ ok: true, ...answers[m.type]?.(m) }),
    },
    windows: { getCurrent: async () => ({ id: 1 }), onFocusChanged: on() },
    tabs: {
      query: async () => [{ ...tab }],
      get: async () => ({ ...tab }),
      update: async (_id, o) => { if (o.url) b.go(o.url); return { ...tab } },
      onActivated: events.activated, onUpdated: events.updated, onCreated: events.created,
    },
    permissions: { request: async () => true, contains: async () => false },
    scripting: {
      async executeScript({ files, func, args = [] }) {
        const w = site.contentWindow
        if (files) {
          for (const f of files) {
            await new Promise((r) => {
              const s = w.document.createElement('script')
              s.src = '/__ext/' + f.split('/').pop()
              s.onload = r
              w.document.head.append(s)
            })
          }
          return [{ result: null }]
        }
        return [{ result: out(await w.eval('(' + func + ')')(...back(args))) }]
      },
    },
  }
  const say = () => {
    const host = tab.url ? new URL(tab.url).hostname : ''
    const [letter, color] = ICONS[host] ?? ['', '#c9c4ba']
    const own = tab.url.includes('/__ext/')
    $('#tab i').textContent = letter
    $('#tab i').style.background = own ? 'url(/__ext/icons/icon-32.png) center / 100%' : color
    $('#tab b').textContent = tab.title
    $('#url').textContent = own ? 'Jatayu' : tab.url.replace('https://', '')
    for (const f of events.updated.all) f(1, { url: tab.url, title: tab.title }, { ...tab })
  }
  site.addEventListener('load', () => {
    const w = site.contentWindow
    tab.status = 'complete'
    tab.url = out(w.location.href)
    tab.title = w.document.title
    w.addEventListener('pagehide', () => (tab.status = 'loading'))
    say()
  })
  const b = (window.__b = {
    chrome, tab, store,
    lines: null, asked: [], results: [],
    go(url) {
      return new Promise((r) => {
        site.addEventListener('load', () => r(), { once: true })
        tab.status = 'loading'
        site.src = back(url)
      })
    },
    /** What the app would answer, a line at a time. */
    fetch: async (url, init) => {
      const body = JSON.parse(init.body)
      if (url.endsWith('/result')) {
        b.results.push(body)
        return { ok: true, json: async () => ({ taken: true }) }
      }
      b.asked.push(body)
      const enc = new TextEncoder()
      const stream = new ReadableStream({
        start(c) {
          b.lines = { put: (o) => c.enqueue(enc.encode(JSON.stringify(o) + '\n')), end: () => c.close() }
          init.signal.addEventListener('abort', () => { try { c.error(new DOMException('x', 'AbortError')) } catch {} })
        },
      })
      return { ok: true, body: stream }
    },
    say,
  })
}

const SHELL = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Browser</title><link rel="stylesheet" href="/src/styles/fonts.css"><style>
  * { box-sizing: border-box; margin: 0 }
  html, body { width: ${W}px; height: ${H}px; overflow: hidden; font: 500 14px/1.4 "Inter Variable", "Inter", sans-serif; color: #2b2823; background: #e4e1da; -webkit-font-smoothing: antialiased }
  .tabs { height: 36px; padding: 4px 14px 0; display: flex; align-items: center; gap: 14px; color: #77716a }
  #tab { width: 268px; height: 32px; padding: 0 12px; border-radius: 11px 11px 0 0; background: #faf9f7; display: flex; align-items: center; gap: 9px; color: #2b2823; font-size: 13px }
  #tab i { width: 17px; height: 17px; flex: none; border-radius: 5px; display: grid; place-items: center; font: 700 10.5px "Inter Variable"; color: #fff } #tab b { flex: 1; min-width: 0; font-weight: 540; white-space: nowrap; overflow: hidden; text-overflow: ellipsis }
  .tabs .dots { margin-left: auto; display: flex; gap: 9px } .tabs .dots i { width: 12px; height: 12px; border-radius: 6px; background: #cbc6bc }
  .bar { height: 44px; padding: 0 14px 0 18px; display: flex; align-items: center; gap: 15px; background: #faf9f7; border-bottom: 1px solid #e2ded5; color: #6d675f }
  svg { width: 17px; height: 17px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round }
  .bar .where { flex: 1; height: 32px; padding: 0 14px; border-radius: 16px; background: #efece6; display: flex; align-items: center; gap: 9px; font-size: 13.5px; color: #3c3832 } .bar .where svg { width: 13px; height: 13px; color: #7d776d }
  #ext { position: relative; width: 34px; height: 34px; border: 0; background: none; border-radius: 9px; display: grid; place-items: center } #ext:hover, #ext.on { background: #e9e5dc } #ext img { width: 23px; height: 23px }
  #ext span { position: absolute; right: -3px; bottom: -2px; min-width: 17px; height: 17px; padding: 0 3px; border-radius: 5px; background: #2f6f62; color: #fff; font: 700 11.5px/17px "Inter Variable"; text-align: center } #ext span:empty { display: none }
  .in { height: ${H - TOP}px; display: flex; background: #fff } iframe { border: 0; display: block; color-scheme: normal }
  #site { flex: 1; min-width: 0; height: 100% } #panel { width: 380px; height: 100%; border-left: 1px solid #dcd7cc; display: none }
  #menu { position: absolute; right: 10px; top: ${TOP + 2}px; width: 320px; border-radius: 12px; background: #fff; box-shadow: 0 18px 50px rgba(40,34,24,.28), 0 0 0 1px rgba(40,34,24,.1); visibility: hidden }
  #blocked { position: absolute; left: 0; top: ${TOP}px; width: 100%; height: ${H - TOP}px; display: none }
  ${FILM_CSS}
</style></head><body>
<div class="tabs"><div id="tab"><i></i><b></b><svg viewBox="0 0 24 24" style="width:13px;height:13px"><path d="M6 6l12 12M18 6L6 18"/></svg></div><svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg><span class="dots"><i></i><i></i><i></i></span></div>
<div class="bar"><svg viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7"/></svg><svg viewBox="0 0 24 24" style="opacity:.4"><path d="M9 5l7 7-7 7"/></svg><svg viewBox="0 0 24 24"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4"/></svg>
<div class="where"><svg viewBox="0 0 24 24"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg><span id="url"></span></div>
<button id="ext" aria-label="Jatayu"><img src="/__ext/icons/icon-48.png" alt=""><span></span></button></div>
<div class="in"><iframe id="site" name="site"></iframe><iframe id="panel" name="panel"></iframe></div>
<iframe id="menu" name="menu"></iframe><iframe id="blocked" name="blocked"></iframe>
</body></html>`

const TYPES = { html: 'text/html', js: 'text/javascript', css: 'text/css', png: 'image/png', json: 'application/json' }

export async function openBrowser(o = {}) {
  const chrome = await browser()
  const context = await chrome.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: o.dpr ?? DPR, timezoneId: 'Europe/Lisbon', locale: 'en-US', colorScheme: 'light' })
  context.setDefaultTimeout(15000)
  await context.clock.setFixedTime(new Date(o.now ?? NOW))
  await context.route(`${BASE}/__browser`, (r) => r.fulfill({ contentType: 'text/html', body: SHELL }))
  await context.route(`${BASE}/__site/**`, (r) => {
    const body = SITES[new URL(r.request().url()).pathname.replace('/__site/', '')]
    return r.fulfill(body ? { contentType: 'text/html', body } : { status: 404 })
  })
  await context.route(`${BASE}/__ext/**`, (r) => {
    const name = new URL(r.request().url()).pathname.replace('/__ext/', '')
    const file = join(EXTENSION, name)
    if (name.includes('..') || !existsSync(file)) return r.fulfill({ status: 404 })
    let body = readFileSync(file)
    // Its type is the system's, which on this machine is nobody's: Inter.
    if (name.endsWith('.html')) {
      body = body.toString().replace('</head>', `<link rel="stylesheet" href="/src/styles/fonts.css"><style>:root { font-family: "Inter Variable", "Inter", sans-serif } ${FILM_CSS} * { caret-color: transparent !important }</style><script src="limits.js"></script><script>window.chrome = window.browser = parent.__b.chrome; window.fetch = parent.__b.fetch</script></head>`)
    }
    return r.fulfill({ contentType: TYPES[name.split('.').pop()] ?? 'text/plain', body })
  })
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(`${BASE}/__browser`)
  await page.evaluate(shell, { LOCAL: `${BASE}/__site/`, ICONS, VIDEO })

  const run = (f, a) => page.evaluate(f, a)
  let calls = 0
  const b = {
    page,
    errors,
    surface: { page, kind: 'window', viewport: { width: W, height: H }, dpr: o.dpr ?? DPR },
    site: page.frameLocator('#site'),
    side: page.frameLocator('#panel'),
    pop: page.frameLocator('#menu'),
    ext: page.locator('#ext'),
    async go(url) {
      await run((u) => window.__b.go(u), url)
      await settle(page, 300)
    },
    /** What this browser's connection may do: ['heartbeats', 'clip', 'ask', 'act']. */
    can: (list) => run((c) => void (window.__b.store.config.can = c), list),
    /** The extension's options page, before it is connected to anything. */
    async options() {
      await run(() => new Promise((r) => {
        window.__b.store.config.can = null
        const f = document.querySelector('#site')
        f.addEventListener('load', () => r(), { once: true })
        f.src = '/__ext/options.html'
      }))
      await settle(page, 400)
    },
    /** The options page moves until a part of it is `gap` from the top. */
    slide: (sel, gap, k) => run(([sel, gap, k]) => {
      const w = document.querySelector('#site').contentWindow
      const all = w.document.scrollingElement
      const y = w.document.querySelector(sel).getBoundingClientRect().top + all.scrollTop - gap
      all.scrollTop = y * k
    }, [sel, gap, k]),
    /** The mark on the button after a save from a key or a menu (clip.js). */
    badge: (text) => run((s) => void (document.querySelector('#ext span').textContent = s), text),
    async menu(open) {
      if (open) {
        await run(() => new Promise((r) => {
          const f = document.querySelector('#menu')
          f.onload = r
          f.src = '/__ext/popup.html'
        }))
        await page.waitForTimeout(250)
      }
      await run((open) => {
        const f = document.querySelector('#menu')
        if (open) f.style.height = f.contentDocument.body.scrollHeight + 'px'
        f.style.visibility = open ? 'visible' : 'hidden'
        document.querySelector('#ext').classList.toggle('on', open)
      }, open)
    },
    /** The menu grows by what it says. */
    fit: () => run(() => { const f = document.querySelector('#menu'); f.style.height = '0'; f.style.height = f.contentDocument.body.scrollHeight + 'px' }),
    async panel(open) {
      await run((open) => {
        const f = document.querySelector('#panel')
        document.querySelector('#ext').classList.toggle('on', open)
        f.style.display = open ? 'block' : 'none'
        if (!open) return void (f.src = 'about:blank')
        return new Promise((r) => { f.onload = r; f.src = '/__ext/sidepanel.html' })
      }, open)
      await page.waitForTimeout(400)
    },
    /** The site is closed: the extension's own page, where the site was. */
    async closed(host) {
      await run((host) => new Promise((r) => {
        const f = document.querySelector('#blocked')
        f.onload = r
        f.src = '/__ext/blocked.html?limit=video&to=' + encodeURIComponent('https://' + host + '/')
        f.style.display = 'block'
        Object.assign(window.__b.tab, { url: 'https://' + host + '/', title: 'Closed for now' })
        window.__b.say()
      }), host)
      await page.waitForTimeout(400)
    },
    // ── the app, answering the panel ──
    /** After a question is sent: until the page is read and the question is out. */
    async asked() {
      await page.waitForFunction(() => window.__b.lines)
      await b.emit({ type: 'conversation', id: 'c1' })
      await b.emit({ type: 'started', messageId: 'm1' })
    },
    emit: (line) => run((l) => window.__b.lines.put(l), line),
    async over() {
      await b.emit({ type: 'finished', messageId: 'm1' })
      await run(() => { window.__b.lines.end(); window.__b.lines = null })
      await page.waitForTimeout(150)
    },
    /** Round the words of something in one of the frames ('#blocked'), which
     *  is often in a box as wide as its page. */
    async around(frame, text) {
      const r = await page.frameLocator(frame).getByText(text).evaluate((el) => {
        const range = document.createRange()
        range.selectNodeContents(el)
        const { x, y, width: w, height: h } = range.getBoundingClientRect()
        return { x, y, w, h }
      })
      const at = await page.locator(frame).boundingBox()
      return { ...r, x: r.x + at.x, y: r.y + at.y }
    },
    /** Ask for something to be done in the tab. Comes back when it is done, or
     *  when the extension has put up a card about it. */
    async call(tool, args) {
      const callId = `t${++calls}`
      await b.emit({ type: 'tab', callId, tool, arguments: args })
      await page.waitForFunction((id) => window.__b.results.some((r) => r.callId === id) || document.querySelector('#panel').contentDocument.querySelector('.card.ask'), callId)
      await page.waitForTimeout(150)
      return callId
    },
    /** Until a call is answered; what came of it. */
    async done(callId) {
      await page.waitForFunction((id) => window.__b.results.some((r) => r.callId === id), callId)
      await page.waitForTimeout(150)
      return run((id) => window.__b.results.find((r) => r.callId === id), callId)
    },
    /** The number the extension gave something on the page as last read. */
    async ref(label) {
      const seen = await run(() => window.__b.results.at(-1)?.result?.page ?? window.__b.asked.at(-1)?.page?.text ?? '')
      const m = new RegExp(`\\[(e\\d+)\\][^\\n]*“${label}”`).exec(seen)
      if (!m) throw new Error(`the page as the extension read it has no “${label}”:\n${seen}`)
      return m[1]
    },
  }
  return b
}
