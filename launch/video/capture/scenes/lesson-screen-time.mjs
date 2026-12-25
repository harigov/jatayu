// What the lesson on Screen time (lessons/screen-time.mjs) stages of its own,
// over Sam's screen time in capture/sam/body.mjs: two weeks written down to
// the minute, on a laptop and a phone, with one afternoon that went to the
// news; a goal with nothing counted yet; and a browser on the desk that shows
// the extension's own page (extensions/browser/blocked.html) when a site is
// closed.

import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { BASE } from '../world.mjs'

const EXTENSION = join(dirname(fileURLToPath(import.meta.url)), '../../../../extensions/browser')

/** id: [name, color]. News is not here: the lesson makes it. Five and News are
 *  six, as many as the app's bar draws before it folds the small ones into a
 *  gray one (CAP in ScreenTimeShare.svelte): gray is to mean only “no category”. */
const CATEGORIES = {
  drawing: ['Drawing', '#4338ca'],
  admin: ['Studio admin', '#0f766e'],
  chat: ['Chat', '#0369a1'],
  social: ['Social', '#a21caf'],
  fun: ['Entertainment', '#be123c'],
}
/** short name: [kind, id or host, name, category or null, titles]. */
const THINGS = {
  canvas: ['app', 'canvas', 'Canvas', 'drawing', ['The Lantern Keeper, spread 15', 'The Lantern Keeper, cover', 'The Lantern Keeper, chapter four']],
  mail: ['app', 'mail', 'Mail', 'admin', ['Inbox']],
  jatayu: ['app', 'jatayu', 'Jatayu', 'admin', ['Home', 'Tasks', 'Calendar']],
  tidepool: ['app', 'tidepool', 'Tidepool', 'fun', ['Tidepool']],
  news: ['site', 'harbourreview.example', '', null, ['The week in five stories', 'Why the last ferry still runs', 'Who owns the waterfront?', 'A winter of storms']],
  chirrup: ['site', 'chirrup.example', 'Chirrup', 'social', ['Home']],
  sketch: ['site', 'morningsketch.example', 'The Morning Sketch', 'drawing', ['One drawing a day: hands']],
  paper: ['site', 'paperandpine.example', 'Paper & Pine', 'admin', ['Cold pressed paper, 300 gsm']],
  channel: ['site', 'channel.example', 'Channel', 'fun', ['Mixing a night blue', 'How linen is woven']],
  pchirrup: ['app', 'app.chirrup', 'Chirrup', 'social', ['']],
  pchat: ['app', 'app.chat', 'Chat', 'chat', ['']],
  pchannel: ['app', 'app.channel', 'Channel', 'fun', ['']],
}
/** Minutes of news and of the social site, by the Monday, Monday to Sunday.
 *  The app's week begins on a Sunday: last week's news (November 29 to
 *  December 5) is 426 minutes, a third more than the 320 of the week before. */
const NEWS = { '2026-11-30': [62, 71, 48, 102, 66, 38, 44], '2026-11-23': [52, 47, 44, 58, 49, 35, 39], '2026-11-16': [41, 36, 44, 30, 38, 27, 35] }
const SOCIAL = { '2026-11-30': [48, 55, 41, 60, 52, 47, 45], '2026-11-23': [41, 38, 44, 40, 46, 39, 36] }

/** Thursday the 3rd, the day the lesson opens: [device, 'HH:MM', [thing, minutes]...]. */
const THURSDAY = [
  ['laptop', '07:52', ['mail', 9], ['jatayu', 5]],
  ['laptop', '09:32', ['canvas', 58], ['mail', 4], ['canvas', 52], ['paper', 5], ['canvas', 57]],
  ['laptop', '14:06', ['canvas', 16], ['news', 34], ['chirrup', 38], ['news', 50], ['mail', 5]],
  ['laptop', '20:50', ['news', 18], ['channel', 16]],
  ['phone', '07:22', ['pchirrup', 9], ['pchat', 4]],
  ['phone', '12:52', ['pchat', 6]],
  ['phone', '22:12', ['pchirrup', 13], ['pchat', 4]],
]
const MONDAY = [
  ['phone', '07:24', ['pchirrup', 17], ['pchat', 3]],
  ['laptop', '07:55', ['mail', 11], ['jatayu', 8]],
]

/** The limit that was there, and the one the lesson adds. */
export const LIMITS = {
  video: { id: 'video', name: 'Video', sites: ['channel.example'], apps: ['app.channel'], enabled: true, dailyMinutes: null, sessionMinutes: 15, sessionsPerDay: 3, cooldownMinutes: null, days: [], windowStart: null, windowEnd: null },
  news: { id: 'news', name: '', sites: ['harbourreview.example'], apps: [], enabled: true, dailyMinutes: 0, sessionMinutes: null, sessionsPerDay: null, cooldownMinutes: null, days: [1, 2, 3, 4, 5], windowStart: '09:00', windowEnd: '17:00' },
}

/** Runs in the page, at the end of mock-screentime.ts. */
function glue(D) {
  const catId = (k) => `screen-cat-${k}`
  seeded = true
  categories.length = 0
  Object.entries(D.CATEGORIES).forEach(([k, [name, color]], i) => categories.push({ id: catId(k), name, color, builtin: '', sortOrder: i, createdAt: SEEDED_AT, updatedAt: SEEDED_AT }))
  labels.length = 0
  for (const [kind, id, name, cat] of Object.values(D.THINGS)) if (cat) labels.push(label({ id: `screen-app-${kind}-${id.split('.').join('-')}`, key: `${kind}:${id}`, kind, name, category: catId(cat) }))
  BROWSERS.add('browser')
  spans = []
  spanCount = 0
  const PHONE_NAME = 'Sam’s phone'
  const put = (device, start, minutes, thing, n) => {
    const [kind, id, name, , titles] = D.THINGS[thing]
    const base = { device: device === 'phone' ? PHONE_NAME : 'laptop', title: titles[n % titles.length], start, end: start + minutes * MINUTE }
    if (kind === 'app') pushSpan({ ...base, collector: device === 'phone' ? 'android' : 'x11', kind, app: id, name, host: '' })
    else {
      pushSpan({ ...base, collector: 'x11', kind: 'app', app: 'browser', name: 'Browser', host: '', title: '' })
      pushSpan({ ...base, collector: 'browser', kind, app: 'browser', name: '', host: id })
    }
  }
  const day = (date, rows) => {
    const midnight = startOfDay(date).getTime()
    let n = hash(date) % 7
    for (const [device, from, ...things] of rows) {
      const [h, m] = from.split(':').map(Number)
      let at = midnight + (h * 60 + m) * MINUTE
      for (const [thing, minutes] of things) {
        if (minutes <= 0) continue
        put(device, at, minutes, thing, n++)
        at += minutes * MINUTE
      }
    }
  }
  const clock = (m) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`
  const today = todayIso()
  for (let back = 29; back >= 0; back--) {
    const date = addDays(today, -back)
    if (date === '2026-12-07') { day(date, D.MONDAY); continue }
    if (date === '2026-12-03') { day(date, D.THURSDAY); continue }
    const rnd = prng(hash(`lesson-screen/${date}`))
    const r = (a, b) => Math.round(a + rnd() * (b - a))
    const dow = (startOfDay(date).getDay() + 6) % 7
    const week = addDays(date, -dow)
    const news = D.NEWS[week]?.[dow] ?? r(22, 40)
    const social = D.SOCIAL[week]?.[dow] ?? r(26, 38)
    const bed = Math.round(social * 0.35)
    const early = Math.round(social * 0.2)
    if (dow > 4) {
      day(date, [
        ['phone', clock(r(520, 540)), ['pchirrup', early], ['pchat', r(4, 9)], ['pchannel', r(6, 11)]],
        ['laptop', clock(r(630, 660)), ['news', news], ['chirrup', social - bed - early], ['jatayu', r(8, 14)], ['sketch', r(6, 14)]],
        ['laptop', clock(r(1215, 1230)), ['channel', r(24, 38)], ['tidepool', r(4, 8)]],
        ['phone', clock(r(1320, 1335)), ['pchirrup', bed], ['pchat', r(5, 12)]],
      ])
      continue
    }
    const after = Math.round(news * 0.62)
    day(date, [
      ['phone', clock(r(438, 446)), ['pchirrup', early], ['pchat', r(3, 6)]],
      ['laptop', clock(r(470, 478)), ['mail', r(7, 13)], ['jatayu', r(5, 9)]],
      ['laptop', clock(r(568, 574)), ['tidepool', r(2, 4)], ['canvas', r(48, 62)], ['mail', r(3, 6)], ['canvas', r(40, 52)], [rnd() < 0.5 ? 'paper' : 'sketch', r(4, 9)], ['canvas', r(38, 50)]],
      ['phone', clock(r(768, 776)), ['pchat', r(4, 9)]],
      ['laptop', clock(r(846, 852)), ['canvas', r(28, 44)], ['news', after], ['chirrup', social - bed - early], ['canvas', r(18, 40)], ['mail', r(4, 9)]],
      ['laptop', clock(r(1240, 1250)), ['news', news - after], ['channel', r(12, 24)]],
      ['phone', clock(r(1325, 1340)), ['pchirrup', bed], ['pchat', r(3, 8)]],
    ])
  }
  spans.sort((a, b) => a.start - b.start)
  settings.limits = D.LIMITS
  shell.device = 'laptop'
}

const GOAL = `
;goals.push({ ...goal('goal-afternoons', 'area-studio', 'Get my afternoons back', 'active', null, 20), why: 'The light is best between two and four.', targets: [] })
`

/** What `open` takes. */
const world = (limits) => ({
  append: {
    'mock-screentime.ts': `;(${glue})(${JSON.stringify({ CATEGORIES, THINGS, NEWS, SOCIAL, THURSDAY, MONDAY, LIMITS: limits })});`,
    'mock-db.ts': GOAL,
  },
})
export const staging = {
  ...world([LIMITS.video]),
  // Nothing waits in Activity: a count there is another lesson's.
  answers: { list_notices: 'async () => []' },
}
/** The phones have both limits already. An iPhone's app has no Screen Time in
 *  it until Apple grants it (docs/mobile.md, “The iPhone build”), and says so. */
const phones = world([LIMITS.news, LIMITS.video])
/** Android as it is the first time: nothing is allowed yet, so Focus guard's
 *  switch is followed by what it asks for. */
export const ANDROID = { ...phones, viewport: { width: 360, height: 640 }, query: { phonedenied: '' } }
export const IPHONE = {
  ...phones,
  viewport: { width: 375, height: 667 },
  query: { ios: '' },
  answers: { phone_status: `async (args, was) => {
    const s = await was()
    return { ...s, usage: { ...s.usage, available: false }, guard: { ...s.guard, available: false } }
  }` },
}

// ── the browser on the desk ───────────────────────────────────────────────

/** The page of the extension, as the repository has it. Behind it there is no
 *  extension, only its own arithmetic (limits.js) answering for one. Its type
 *  is the system's, which on this machine is nobody's: it is set in Inter. */
export async function serveExtension(page) {
  const types = { html: 'text/html', js: 'text/javascript', css: 'text/css', png: 'image/png', json: 'application/json' }
  await page.context().route(`${BASE}/__extension/**`, (route) => {
    const name = new URL(route.request().url()).pathname.replace('/__extension/', '')
    const file = join(EXTENSION, name)
    if (name.includes('..') || !existsSync(file)) return route.fulfill({ status: 404 })
    let body = readFileSync(file)
    if (name === 'blocked.html') {
      const stub = `<link rel="stylesheet" href="/src/styles/fonts.css"><style>:root{font-family:"Inter Variable","Inter",system-ui,sans-serif}</style><script>
        const LIMITS = ${JSON.stringify(LIMITS)}
        globalThis.browser = { runtime: { sendMessage: (m) => Promise.resolve({ ok: true, status: globalThis.JatayuLimits.status(LIMITS[m.limitId], globalThis.JatayuLimits.emptyState(Date.now()), Date.now()) }) } }
      </script>`
      body = body.toString().replace('</head>', `${stub}</head>`)
    }
    return route.fulfill({ contentType: types[name.split('.').pop()] ?? 'text/plain', body })
  })
}

/** A plain browser: a tab, an address, and the extension's button. */
export const BROWSER = `
<style>
  #browser .in { display: flex; flex-direction: column; background: #fff }
  #browser .row { flex: none; height: 50px; display: flex; align-items: center; gap: 12px; padding: 0 16px; border-bottom: 1px solid rgba(40,34,24,.08); background: #faf9f7; color: #8b857c }
  #browser .row svg { width: 17px; height: 17px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round }
  #browser input { flex: 1; height: 32px; border: 0; outline: 0; border-radius: 16px; background: #efece6; padding: 0 16px; font: 500 14.5px "Inter Variable", "Inter", sans-serif; color: #26231f }
  #browser input:focus { background: #fff; box-shadow: 0 0 0 2px #7f9be0 }
  #browser .ext { width: 32px; height: 32px; border-radius: 8px; display: grid; place-items: center }
  #browser .ext img { width: 21px; height: 21px }
  #browser .page { flex: 1; position: relative; overflow: hidden; background: #f6f6f4 }
  #browser .page iframe { inset: 0; width: 100%; height: 100% }
  #browser .tiles { position: absolute; left: 0; right: 0; top: 170px; display: flex; justify-content: center; gap: 26px }
  #browser .tile { width: 132px; display: grid; justify-items: center; gap: 12px; font: 500 14.5px "Inter Variable", "Inter", sans-serif; color: #3c3833 }
  #browser .tile i { width: 76px; height: 76px; border-radius: 20px; display: grid; place-items: center; font: 600 30px "Inter Variable", "Inter", sans-serif; color: #fff }
</style>
<div class="row"><svg viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7"/></svg><svg viewBox="0 0 24 24"><path d="M9 5l7 7-7 7"/></svg><svg viewBox="0 0 24 24"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4"/></svg>
<input spellcheck="false" aria-label="Address"><span class="ext"><img src="/__extension/icons/icon-48.png" alt=""></span></div>
<div class="page"><div class="tiles">${[['Morning Sketch', 'M', '#5f8f6b'], ['Harbour Review', 'H', '#b4552f'], ['Channel', 'C', '#b0435a'], ['Paper & Pine', 'P', '#4a6f8a']]
  .map(([name, letter, color]) => `<div class="tile"><i style="background:${color}">${letter}</i>${name}</div>`).join('')}</div></div>`

/** Go to a closed site: what the extension does with it. */
export const closed = (page, limit) => page.evaluate(async (limit) => {
  const host = { news: 'harbourreview.example', video: 'channel.example' }[limit]
  const box = document.querySelector('#browser .page')
  const f = document.createElement('iframe')
  f.src = `/__extension/blocked.html?limit=${limit}&to=${encodeURIComponent(`https://${host}/`)}`
  await new Promise((r) => { f.onload = r; box.append(f) })
  for (const old of [...box.children]) if (old !== f) old.remove()
  // A browser shows whose page this is, not the site's address.
  document.querySelector('#browser header b').textContent = f.contentDocument.title
  document.querySelector('#browser input').value = 'Jatayu'
  document.querySelector('#browser input').blur()
}, limit)

/** Where the words of a line are, not the width it may run to; `frame` is the
 *  frame it is in, for one in the extension's page. */
export async function wordsRect(line, frame) {
  const f = frame ? await frame.boundingBox() : { x: 0, y: 0 }
  const r = await line.evaluate((e) => {
    const all = document.createTreeWalker(e, NodeFilter.SHOW_TEXT)
    const rects = []
    while (all.nextNode()) {
      const range = document.createRange()
      range.selectNodeContents(all.currentNode)
      rects.push(...range.getClientRects())
    }
    const seen = rects.filter((q) => q.width > 0)
    const x = Math.min(...seen.map((q) => q.left))
    const y = Math.min(...seen.map((q) => q.top))
    return { x, y, w: Math.max(...seen.map((q) => q.right)) - x, h: Math.max(...seen.map((q) => q.bottom)) - y }
  })
  return { ...r, x: r.x + f.x, y: r.y + f.y }
}
