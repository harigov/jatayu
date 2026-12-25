// The roll call's world, staged at capture time: the mock backend's modules
// are rewritten in flight (page.route) so every screen speaks for one person
// -- Sam Weatherby, a freelance illustrator in Lisbon -- with no real
// third-party brand on screen. Nothing in ui/ is changed: the served JS is
// fetched, edited by anchored replacements that fail loudly when they miss,
// and handed to the page. Every context the roll call opens gets the same
// world, so the seven apps agree with each other.

import { chromium } from 'playwright-core'
import { DAYS, VIEWPORT, DPR, FILM_CSS, BASE, settle, browser, installHelpers } from '../lib.mjs'

// ── Opening a page with the world staged ─────────────────────────────────

const SEED = `(() => {
  let seed = 42
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
})()`

// lib's browser() forces SwiftShader, which renders a 2880x1800 glass frame
// in 3-16 s on a loaded machine; the same headless Chrome on the GPU (Vulkan)
// takes ~0.3 s and draws the same pixels. ROLL_SWIFTSHADER=1 falls back.
let gpuBrowser
async function rollBrowser() {
  if (process.env.ROLL_SWIFTSHADER) return browser()
  gpuBrowser ??= chromium.launch({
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
      '--autoplay-policy=no-user-gesture-required',
      '--lang=en-GB',
      // As lib's: a sandboxed frame of its own process gets the scale factor
      // twice over, and an email is drawn in half its width.
      '--disable-features=IsolateSandboxedIframes',
    ],
    // Form controls (the time inputs beside the calendar) follow the
    // process locale, not the context's: 14:30, not 02:30 PM, in Lisbon.
    env: { ...process.env, LANG: 'en_GB.UTF-8', LANGUAGE: 'en_GB:en', LC_ALL: 'en_GB.UTF-8' },
  })
  return gpuBrowser
}

/** Close the roll call's own browser (lib's done() closes lib's). */
export async function closeRoll() {
  if (gpuBrowser) await (await gpuBrowser).close()
  gpuBrowser = null
}

// A tooltip comes after half a second of rest, and a captured frame takes
// longer than that to take: at film speed the pointer never rests so long.
const ROLL_CSS = `${FILM_CSS}
  .tooltip { display: none !important; }
`

/**
 * lib.mjs's open(), with the module rewrites registered before the first
 * navigation (lib's open() navigates straight away, so routes added after it
 * would miss the first load). Same clock, zone, seed, theme and CSS.
 */
export async function openStaged(opts = {}) {
  const b = await rollBrowser()
  const when = new Date(DAYS[opts.day] ?? opts.day ?? DAYS.monday)
  const context = await b.newContext({
    viewport: opts.viewport ?? VIEWPORT,
    deviceScaleFactor: opts.dpr ?? DPR,
    timezoneId: 'Europe/Lisbon',
    locale: 'en-GB',
    colorScheme: 'dark',
    reducedMotion: 'no-preference',
  })
  if (opts.ticking) await context.clock.install({ time: when })
  else await context.clock.setFixedTime(when)
  await context.addInitScript(SEED)
  const theme = opts.theme ?? 'dusk'
  await context.addInitScript(
    ({ t, prefs }) => {
      try {
        localStorage.setItem('jatayu.theme', t)
        for (const [k, v] of Object.entries(prefs)) localStorage.setItem(k, v)
      } catch {}
    },
    { t: theme, prefs: opts.prefs ?? {} },
  )
  await stageWorld(context, opts.stage ?? {})
  const page = await context.newPage()
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (m) => {
    if (m.type() === 'error' && /film stage/.test(m.text())) errors.push(m.text())
  })
  const q = new URLSearchParams({ theme, ...(opts.query ?? {}) })
  if (opts.section) q.set('section', opts.section)
  if (opts.unlocked !== false) q.set('unlocked', '')
  await page.goto(`${BASE}/?${q.toString().replace(/=(&|$)/g, '$1')}`, { waitUntil: 'domcontentloaded', timeout: 120_000 })
  await page.addStyleTag({ content: ROLL_CSS })
  // The dev server hands over some hundreds of modules, slowly when others ask too.
  await page.locator('.shell').first().waitFor({ timeout: 180_000 })
  checkStage(context)
  await quietShell(page)
  await settle(page, 600)
  return { context, page, errors, close: () => context.close() }
}

/**
 * What the shell asks for once and Sam has long answered: a recovery code,
 * through the app's own store.
 */
export async function quietShell(page) {
  await installHelpers(page)
  await page.evaluate(async () => {
    const { onboarding } = await window.__jl.mod('/src/lib/onboarding/onboarding.svelte.ts')
    await onboarding.tookUp('recovery')
  })
}

// ── Rewriting served modules ─────────────────────────────────────────────

/** Replace `from` (string or RegExp) in `js`, or throw naming the module. */
function must(js, from, to, where) {
  if (typeof from === 'string' ? !js.includes(from) : !from.test(js)) {
    throw new Error(`film stage: ${where}: anchor not found: ${String(from).slice(0, 80)}`)
  }
  return typeof from === 'string' ? js.split(from).join(to) : js.replace(from, to)
}

/** The index just past the bracket that closes the one at `open`, skipping strings. */
function closing(js, open) {
  const pairs = { '[': ']', '{': '}', '(': ')' }
  const stack = []
  for (let i = open; i < js.length; i++) {
    const c = js[i]
    if (c === '"' || c === "'" || c === '`') {
      for (i++; i < js.length && js[i] !== c; i++) if (js[i] === '\\') i++
      continue
    }
    if (pairs[c]) stack.push(pairs[c])
    else if (c === ']' || c === '}' || c === ')') {
      stack.pop()
      if (stack.length === 0) return i + 1
    }
  }
  throw new Error('film stage: unbalanced literal')
}

/** Replace the literal assigned to top-level `const name = ` with `literal`. */
function replaceConst(js, name, literal, where) {
  const key = `\nconst ${name} = `
  const at = js.indexOf(key)
  if (at < 0) throw new Error(`film stage: ${where}: no const ${name}`)
  const open = at + key.length
  const end = closing(js, open)
  return js.slice(0, open) + literal + js.slice(end)
}

/** Code appended to a module, before its source map comment. */
function append(js, code) {
  const map = js.lastIndexOf('\n//# sourceMappingURL=')
  const tail = map >= 0 ? js.slice(map) : ''
  const head = map >= 0 ? js.slice(0, map) : js
  return `${head}\n;${code}\n${tail}`
}

/** `fn` as an IIFE string, guarded so a slip logs instead of breaking the app. */
function iife(fn, ...args) {
  return `(() => { try { (${fn.toString()})(${args.map((a) => JSON.stringify(a)).join(', ')}) } catch (e) { console.error('film stage ${fn.name}', e) } })()`
}

/** What each context's rewrites did: file -> 'ok' or the miss. */
const applied = new WeakMap()
/** And which files each was to rewrite. */
const asked = new WeakMap()

async function rewrite(context, file, edit) {
  const did = applied.get(context) ?? new Map()
  applied.set(context, did)
  const re = new RegExp(`/src/lib/mock/${file.replace('.', '\\.')}(\\?|$)`)
  await context.route(re, async (route) => {
    const res = await route.fetch()
    const js = await res.text()
    let body = js
    try {
      body = edit(js)
      did.set(file, 'ok')
    } catch (e) {
      // The page gets the module as it is; checkStage throws the miss.
      did.set(file, String(e?.message ?? e))
    }
    await route.fulfill({ response: res, body, headers: { ...res.headers(), 'cache-control': 'no-store' } })
  })
}

/**
 * Throws unless every module of the staged world was asked for and rewritten:
 * a rewrite whose path has moved never runs, and says nothing by itself.
 */
export function checkStage(context) {
  const did = applied.get(context) ?? new Map()
  const bad = (asked.get(context) ?? Object.keys(TRANSFORMS))
    .filter((f) => did.get(f) !== 'ok')
    .map((f) => did.get(f) ?? `film stage: ${f} was never asked for`)
  if (bad.length) throw new Error(bad.join('\n'))
}

// ── The cast ─────────────────────────────────────────────────────────────

const lit = (v) => JSON.stringify(v)
const addrs = (list) => `[${list.map(([n, e]) => `addr(${lit(n)}, ${lit(e)})`).join(', ')}]`

// People who write to Sam. Index matters to the seed's generator (which
// person lands in which mailbox), so the shape of the old list is kept:
// the first three are who the Priority asks land on.
const PEOPLE = [
  ['Marta Quintela', 'marta@tintapress.example.com'],
  ['Joel Okafor', 'joel@harbourquarterly.example.com'],
  ['Priya Nair', 'priya@nairagency.example'],
  ['Lena Hart', 'lena@lenahart.example'],
  ['Rui Matos', 'rui@graficasol.example.com'],
  ['Inês Duarte', 'ines@duarte.example.com'],
  ['Tomás Reis', 'tomas.reis@clubenaval.example.com'],
  ['Mum', 'helen@weatherby.example.com'],
  ['Ana Ferreira', 'ana@ferreira.example.com'],
  ['Bea at the sailing school', 'bea@escoladevela.example.com'],
]
const AUTOMATED = [
  ['Folio Invoicing', 'billing@folio-invoicing.example.com'],
  ['Portfolio', 'hello@portfolio-hosting.example'],
  ['Correio Rápido', 'tracking@correiorapido.example.com'],
  ['Folio Invoicing', 'receipts@folio-invoicing.example.com'],
  ['The Margin', 'odile@themargin.example.com'],
  ['Studio Bookings', 'bookings@studiobookings.example'],
  ['Estação', 'noreply@trains.example'],
  ['Finanças', 'no-reply@financas.example'],
]

const WORK_SUBJECTS = [
  'Re: cover roughs — one more pass',
  'Spring issue: the commission brief',
  'Proofs for the tide poster',
  'Notes from the author call',
  'Re: the colour palette',
  'Quick one before you go',
  'Contract for the picture book',
  'Re: invoice 041',
  'Paper samples arriving Tuesday',
]
const PERSONAL_SUBJECTS = [
  'Re: Saturday',
  'Photos from the regatta',
  'Flights for the wedding',
  'Re: are you free next week',
  'Sailing club AGM — Thursday 8pm',
  'Recipe you asked about',
  "Ana's birthday — thoughts?",
  'Re: the leak in the studio',
]
const AUTOMATED_SUBJECTS = [
  'Invoice 041 has been paid',
  'Your weekly summary',
  'Your parcel has shipped',
  'Receipt for your payment',
  'Drawing the same tree for a year',
  'New booking request',
  'Your train is on time',
  'Annual return due',
]
const SNIPPETS = [
  'Thanks for sending these over — a couple of small thoughts before we sign off,',
  'Just checking in on the roughs — are we still on for',
  'Attaching the brief we talked about. Let me know if the dates work for',
  'Quick update: the print run is now booked for',
  'No rush on this, but I wanted to flag it before',
  "Here's the latest from the author. Happy to talk it through",
]

/**
 * The thread the roll call opens: a client's warm note about the first of the
 * chapter four sketches. The first, not all of them: the brief on Saturday,
 * the day after her answer, tells Sam it is a good time to finish them, and
 * Monday's meeting note has the pencils due to her on Friday.
 */
export const OPEN_THREAD = {
  subject: 'A first look at chapter four',
  from: ['Marta Quintela', 'marta@tintapress.example.com'],
  snippet: "We've just been through your first chapter four sketches and we're all a little in love with the harbour spread.",
  // Sam's message first (collapsed), then Marta's answer (open).
  sentSnippet: 'Here is a first look at chapter four — the harbour at dawn, the lighthouse and the little boats.',
  sent: `<p>Hi Marta,</p><p>Here is a first look at chapter four — the harbour at dawn, the lighthouse and the little boats. Pencils only for now, with the rest of the chapter to come; colour once you're happy with the layouts.</p><p>Best,<br>Sam</p>`,
  reply: `<p>Hi Sam,</p>
<p>We've just been through your first chapter four sketches with the team, and we're all a little in love with the harbour spread. The way the first light falls across the boats is exactly the feeling Lena describes in the manuscript.</p>
<p>Two small things, neither of them urgent: could the lighthouse sit a touch further left, so it clears the gutter? And could the girl's scarf be the same ochre as on the cover?</p>
<p>Otherwise, please carry on just as you are. Friday for the rest of the pencils suits us perfectly.</p>
<p>Warmly,<br>Marta</p>
<p style="color:#8a8a8a;font-size:13px">Marta Quintela · Editor, Tinta Press</p>`,
}

// ── mock-mail.ts ─────────────────────────────────────────────────────────

/** Who writes about what, and what the list shows of it. */
const BY_SENDER = {
  'marta@tintapress.example.com': ['Re: cover roughs — one more pass'],
  'joel@harbourquarterly.example.com': ['Spring issue: the commission brief', 'Proofs for the tide poster'],
  'priya@nairagency.example': ['Re: the Bologna book fair', 'Contract for the picture book'],
  'lena@lenahart.example': ['Notes from the author call', 'Re: the colour palette'],
  'rui@graficasol.example.com': ['Paper samples arriving Tuesday', 'Re: the print run'],
  'ines@duarte.example.com': ['Re: Saturday', 'Photos from the regatta'],
  'tomas.reis@clubenaval.example.com': ['Sailing club AGM — Thursday 8pm'],
  'helen@weatherby.example.com': ['Recipe you asked about', 'Flights for the wedding'],
  'ana@ferreira.example.com': ['Re: are you free next week'],
  'bea@escoladevela.example.com': ['Lessons start again in March'],
}
const SNIP = {
  'Re: cover roughs — one more pass': 'Love where this is going. One small note on the second spread before we lock it —',
  'Spring issue: the commission brief': 'A full page, three spots, and the cover if you fancy it. Brief attached —',
  'Proofs for the tide poster': 'Proofs are back and the blues came out beautifully. Two tiny things —',
  'Re: the Bologna book fair': "I'd love to take your new pages to Bologna. Could we pick six by Friday?",
  'Contract for the picture book': 'Here it is, with the changes we talked about. Have a read when you can —',
  'Notes from the author call': 'Thank you for this morning. I wrote down everything we said about the girl —',
  'Re: the colour palette': 'The ochre is perfect. Could the sea be a little greener in the night scenes?',
  'Paper samples arriving Tuesday': 'Three stocks for the cover: one uncoated, two with a soft matt finish —',
  'Re: the print run': 'We can do two thousand in March, or three thousand in April. Your call —',
  'Re: Saturday': 'Still on for the market? I can bring the car if you bring the coffee.',
  'Photos from the regatta': 'A few of you at the helm. You look far calmer than you were.',
  'Sailing club AGM — Thursday 8pm': 'Agenda attached. Short meeting, long dinner, as ever.',
  'Recipe you asked about': "Your grandmother's fish stew, written out properly this time.",
  'Flights for the wedding': 'I found two that work. Shall I book you on the morning one?',
  'Re: are you free next week': 'Would love to catch up properly. Thursday morning at the studio?',
  'Lessons start again in March': 'Your place is held for the spring course. Same boat, same instructor.',
  'Re: invoice 041': 'Just a gentle nudge on invoice 041 — it was due last Friday.',
  'Drawing the same tree for a year': 'Once a week, the same cork oak from the same bench. What changes when the subject stays still.',
  'Your weekday briefing': 'Rain clearing by noon, the 28 tram is back, and five things worth your evening.',
  'New watercolour papers are in': 'Three new cold-press papers from a mill in the Alps, and a sample pack for the curious.',
  'Your parcel is on its way': 'Your parcel left our Lisbon depot this morning and arrives tomorrow.',
  'Invoice 041 has been paid': 'Tinta Press paid invoice 041. It is on its way to your account.',
  'Quick one before you go': 'Before you disappear for the week — can I send the proofs on Wednesday?',
}

/** Notifications, one of each rather than the same receipt five times. */
const NOTICES = [
  ['Folio Invoicing', 'billing@folio-invoicing.example.com', 'Invoice 041 has been paid', 'Tinta Press paid invoice 041. It is on its way to your account.'],
  ['Studio Bookings', 'bookings@studiobookings.example', 'New booking: studio visit, 14 Dec', 'Ana Ferreira booked the studio for Monday 14 December, 10:00.'],
  ['Correio Rápido', 'tracking@correiorapido.example.com', 'Your parcel has been delivered', 'Delivered to the studio door at 11:42. Signed for by S. Weatherby.'],
  ['Portfolio', 'hello@portfolio-hosting.example', 'Your portfolio this week', '212 visits, most of them to the harbour series. Two new messages.'],
  ['Estação', 'noreply@trains.example', 'Your tickets for Porto', 'Lisboa Santa Apolónia to Porto Campanhã, Saturday 19 December, 09:09.'],
  ['Folio Invoicing', 'billing@folio-invoicing.example.com', 'Invoice 042 was sent', 'Invoice 042 to Harbour Quarterly was sent. Due in 30 days.'],
]

// Everybody is matched by address, here and in the page, where a miss is only
// a sender without their subjects: so the cast has to agree before anything
// opens. And every address is one nobody can own (RFC 2606).
{
  const ADDRESS = /[\w.+-]+@[\w.-]+\w/g
  const cast = new Set(PEOPLE.map(([, email]) => email))
  const named = [...Object.keys(BY_SENDER), OPEN_THREAD.from[1], ...mailRestage.toString().match(ADDRESS)]
  const strangers = named.filter((email) => !cast.has(email))
  const silent = [...cast].filter((email) => !BY_SENDER[email])
  if (strangers.length || silent.length) throw new Error(`film stage: not in PEOPLE: ${strangers.join(', ') || 'none'}; without subjects: ${silent.join(', ') || 'none'}`)
  const real = [...cast, ...AUTOMATED.map(([, email]) => email), ...NOTICES.map(([, email]) => email)].filter((email) => !/\.example(\.com)?$/.test(email))
  if (real.length) throw new Error(`film stage: somebody could own ${real.join(', ')}`)
  // Nor a street with a number on it: Lisbon has a Rua of nearly any name.
  const street = [OPEN_THREAD.sent, OPEN_THREAD.reply, ...Object.values(SNIP), ...NOTICES.flat()].find((t) => /\b(Rua|Avenida|Av\.|Travessa|Largo|Praça)\b/.test(t))
  if (street) throw new Error(`film stage: a real address could be in: ${street.slice(0, 80)}`)
}

function mailRestage(m, open, bySender, snip, notices) {
  const { seed } = m
  {
    let n = 0
    const sorted = seed.threads.filter((t) => t.category === 'notification').sort((a, b) => b.lastDate.localeCompare(a.lastDate))
    for (const t of sorted) {
      const [name, email, subject, snippet] = notices[n++ % notices.length]
      const who = { name, email }
      t.participants = [who]
      t.subject = subject
      t.snippet = snippet
      for (const x of [...seed.messages.values()].filter((x) => x.threadId === t.id)) {
        x.from = who
        x.subject = subject
        x.snippet = snippet
      }
    }
  }
  const inbox = (t) => (seed.threadMailboxes.get(t.id) ?? []).some((id) => id.endsWith('-inbox'))
  const msgsOf = (t) => [...seed.messages.values()].filter((x) => x.threadId === t.id).sort((a, b) => a.date.localeCompare(b.date))
  const bare = (s) => s.replace(/^Re: /, '')
  // Subjects that fit who sent them, for the people in the Inbox.
  const used = {}
  const people = seed.threads
    .filter((t) => inbox(t) && (t.category === 'important' || t.category === 'other'))
    .sort((a, b) => b.lastDate.localeCompare(a.lastDate))
  for (const t of people) {
    const from = t.participants.find((p) => p.email !== m.ME.email)
    const list = from && bySender[from.email]
    if (!list) continue
    const n = (used[from.email] = (used[from.email] ?? -1) + 1)
    const subject = list[n % list.length]
    t.subject = subject
    for (const x of msgsOf(t)) x.subject = x === msgsOf(t)[0] ? subject : `Re: ${bare(subject)}`
  }
  // A printer sends proofs, not the magazine's art director.
  const reassign = { 'Proofs for the tide poster': { name: 'Rui Matos', email: 'rui@graficasol.example.com' } }
  for (const t of seed.threads) {
    const who = reassign[t.subject]
    if (!who) continue
    const old = t.participants.find((p) => p.email !== m.ME.email)
    if (!old) continue
    t.participants = t.participants.map((p) => (p.email === old.email ? who : p))
    for (const x of msgsOf(t)) {
      if (x.from.email === old.email) x.from = who
      x.to = x.to.map((p) => (p.email === old.email ? who : p))
    }
  }
  // What the list shows of each, by subject.
  for (const t of seed.threads) {
    const s = snip[t.subject] ?? snip[bare(t.subject)]
    if (!s) continue
    t.snippet = s
    const last = msgsOf(t).at(-1)
    if (last) last.snippet = s
  }

  // The thread the roll call opens: Sam's sketches, and Marta's answer.
  const rows = people.filter((t) => !t.followUp && !t.snoozedUntil && t.category === 'important')
  const t = rows[3] ?? rows[0]
  if (!t) return
  const msgs = msgsOf(t)
  const marta = { name: open.from[0], email: open.from[1] }
  const me = m.ME
  for (const x of msgs.slice(0, -2)) {
    seed.messages.delete(x.id)
    seed.bodies.delete(x.id)
  }
  const keep = msgs.slice(-2)
  const last = keep.at(-1)
  const at = (daysBack, h, min) => {
    const d = new Date()
    d.setDate(d.getDate() - daysBack)
    d.setHours(h, min, 0, 0)
    return d.toISOString()
  }
  if (keep.length === 2) {
    const first = keep[0]
    Object.assign(first, { from: me, to: [marta], subject: open.subject, date: at(4, 19, 5), snippet: open.sentSnippet, hasAttachments: false, invite: null })
    first.flags = { ...first.flags, seen: true }
    seed.bodies.set(first.id, open.sent)
    seed.attachments.delete(first.id)
  }
  Object.assign(last, { from: marta, to: [me], subject: `Re: ${open.subject}`, date: at(3, 16, 40), snippet: open.snippet, hasAttachments: false, invite: null })
  last.flags = { ...last.flags, seen: false, flagged: false }
  seed.bodies.set(last.id, open.reply)
  seed.attachments.delete(last.id)
  seed.recentActions.delete(t.id)
  Object.assign(t, {
    subject: open.subject,
    participants: [marta, me],
    messageCount: keep.length,
    unreadCount: 1,
    snippet: open.snippet,
    starred: false,
    hasAttachments: false,
    lastDate: last.date,
    sortedAs: null,
  })
  // Marta once in the Inbox: her other thread is Lena's.
  const lena = { name: 'Lena Hart', email: 'lena@lenahart.example' }
  const alt = [
    ['The endpapers', 'What if the endpapers were the tide table from chapter one? Just a thought —'],
    ['The dedication page', "I'd like to dedicate it to my grandmother. Could there be a tiny lighthouse under the words?"],
    ['Reading at the bookshop', 'They have asked us both for a reading in March. Would you draw live?'],
  ]
  let k = 0
  for (const o of people) {
    if (o === t || !o.participants.some((p) => p.email === marta.email)) continue
    const [subject, snippet] = alt[k++ % alt.length]
    o.participants = o.participants.map((p) => (p.email === marta.email ? lena : p))
    o.subject = subject
    o.snippet = snippet
    for (const x of msgsOf(o)) {
      if (x.from.email === marta.email) x.from = lena
      x.to = x.to.map((p) => (p.email === marta.email ? lena : p))
      x.subject = x === msgsOf(o)[0] ? subject : `Re: ${subject}`
      x.snippet = snippet
    }
  }
  globalThis.__filmOpenThread = t.id
}

function stageMail(js) {
  const W = 'mock-mail.ts'
  js = replaceConst(js, 'PEOPLE', addrs(PEOPLE), W)
  js = replaceConst(js, 'AUTOMATED', addrs(AUTOMATED), W)
  js = replaceConst(js, 'WORK_SUBJECTS', lit(WORK_SUBJECTS), W)
  js = replaceConst(js, 'PERSONAL_SUBJECTS', lit(PERSONAL_SUBJECTS), W)
  js = replaceConst(js, 'AUTOMATED_SUBJECTS', lit(AUTOMATED_SUBJECTS), W)
  js = replaceConst(js, 'SNIPPETS', lit(SNIPPETS), W)
  // Newsletters: same four ways out, fictional senders.
  js = must(js, 'addr("The Economist", "newsletter@economist.example.com"),\n\t\tsubject: "The week in five stories"', 'addr("The Margin", "odile@themargin.example.com"),\n\t\tsubject: "Drawing the same tree for a year"', W)
  js = must(js, '"The Morning Edition", "hello@morning-edition.example.com"', '"The Morning Sketch", "hello@morningsketch.example.com"', W)
  js = must(js, 'addr("Northwind Outfitters", "offers@northwind.example.com"),\n\t\tsubject: "Up to 40% off, this weekend only"', 'addr("Papelaria do Farolim", "ola@farolim.example.com"),\n\t\tsubject: "New watercolour papers are in"', W)
  js = must(js, 'addr("Amazon", "shipment-tracking@amazon.example.com"),\n\t\tsubject: "Your order has shipped"', 'addr("Correio Rápido", "tracking@correiorapido.example.com"),\n\t\tsubject: "Your parcel is on its way"', W)
  js = must(js, '"Can you confirm the Saturday booking by tonight?"', '"Can you confirm the spring cover by tonight?"', W)
  js = must(js, '"Just need a yes or no so I can tell the venue —"', '"Just need a yes or no so I can tell the printer —"', W)
  js = must(js, '"Need your sign-off on the renewal before Friday"', '"Need your signature on the contract before Friday"', W)
  js = must(js, '"Legal are waiting on this one, sorry to chase —"', '"The publisher is waiting on this one, sorry to chase —"', W)
  js = must(js, '"Are you free to look at this before the call?"', '"Are you free to look at the new pages before our call?"', W)
  js = must(js, '"Claude Desktop"', '"Phone"', W)
  js = must(js, /"Design review",\s+"Boat club committee",\s+"1:1",\s+"Client call",\s+"Interview debrief"/, '"Cover review", "Sailing club committee", "Studio visit", "Client call", "Print check"', W)
  js = must(js, '"Meeting room 2"', '"The studio"', W)
  js = must(js, 'to: [addr("Petra Raman", "petra@example.com")]', 'to: [addr("Marta Quintela", "marta@tintapress.example.com")]', W)
  js = must(js, 'subject: "Re: Q3 numbers — one more pass"', 'subject: "Re: cover roughs — one more pass"', W)
  js = must(js, '"<p>Looks right to me, one small note on the second table —</p>"', '"<p>Looks right to me, one small note on the second spread —</p>"', W)
  js = append(js, iife(function filmMail(open, bySender, snip, notices) {
    mailRestage({ seed, ME }, open, bySender, snip, notices)
  }, OPEN_THREAD, BY_SENDER, SNIP, NOTICES).replace('mailRestage(', `(${mailRestage.toString()})(`))
  return js
}

// ── mock-db.ts: accounts, calendars, events, projects, tasks, notes ──────

function dbRestage() {
  // Accounts: names and addresses of Sam's own.
  for (const a of accounts) {
    if (a.id === 'acct-google') Object.assign(a, { displayName: 'Studio', address: 'sam@studio.weatherby.example.com' })
    if (a.id === 'acct-fastmail') {
      Object.assign(a, { displayName: 'Personal', address: 'sam@weatherby.example.com' })
      a.identities = (a.identities ?? []).map((i) => ({ ...i, name: 'Sam Weatherby', address: 'sam@weatherby.example.com', signatureHtml: '' }))
    }
  }
  // Calendars: the publisher's shared one (read-only), Home and Studio.
  for (let i = calendars.length - 1; i >= 0; i--) {
    const c = calendars[i]
    if (c.id === 'c-work') c.name = 'Tinta Press'
    if (c.id === 'c-holidays') calendars.splice(i, 1)
    if (c.id === 'c-google-work') c.name = 'Studio'
  }
  // Events: a freelancer's week, not an office's, and the week the brief
  // describes (opening-data.mjs, WEEK_EVENTS): the cover review is Monday's
  // one meeting and Tuesday is clear. rollCalendar adds the other three.
  const elsewhere = new Set(['ev-3', 'ev-5'])
  const drop = new Set(['Stand-up', 'Retro', 'Workshop', 'All hands', 'Design sync', 'Spring bank holiday'])
  const rename = {
    'Design review': ['Cover review', 'Tinta Press'],
    'One-to-one': ['Proof check', ''],
    'Quarterly planning': ['Production meeting', ''],
    'Focus time': ['Studio time', ''],
  }
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i]
    if (drop.has(e.title) || elsewhere.has(e.id) || e.id === 'ev-now') {
      events.splice(i, 1)
      continue
    }
    const r = rename[e.title]
    if (r) {
      e.title = r[0]
      e.location = r[1]
      e.description = ''
      if (e.attendees) e.attendees = ['Marta Quintela <marta@tintapress.example.com>', 'Lena Hart <lena@lenahart.example>', 'sam@studio.weatherby.example.com']
      if (e.organizer) e.organizer = 'Marta Quintela'
    }
  }
  // Two projects of Sam's own: the new studio, and the portfolio.
  const project = { 'Move house': 'The new studio', 'Rebuild the site': 'The portfolio' }
  for (const p of projects) p.name = project[p.name] ?? p.name
  // Tasks that read as a developer's.
  const task = {
    'Move the build to the new runner': 'Photograph the finished spreads',
    'Import the old archive': 'Scan the old sketchbooks',
    'Pack the study': 'Pack the drawing desk',
    'Box up the books': 'Box up the picture books',
  }
  for (const t of tasks) t.title = task[t.title] ?? t.title
  // Sam has looked at what the assistant did (the count beside Assistant).
  for (const r of runs) r.seen = true
}

function stageDb(js) {
  const W = 'mock-db.ts'
  // "Sam" is the person using the app, not a colleague.
  js = must(js, '"Planning with Sam"', '"Planning with Ana"', W)
  js = must(js, '"Sam and you went through the spring schedule. The launch moves a week later."', '"Ana and you went through the spring schedule. The studio move is a week later."', W)
  js = must(js, '"Sam — send the revised timeline by Thursday."', '"Ana — send the revised timeline by Thursday."', W)
  // On 19 November, when Thursday's meeting card says they last met.
  js = must(js, /("Planning with Ana",\s*"meeting",\s*\[[^\]]*\],\s*)1,(\s*)1,/, '$118,$218,', W)
  return append(js, iife(dbRestage))
}

// ── mock-calendar.ts: no office series; mock-proposals.ts: nothing waiting ─

function stageCalendar(js) {
  return append(
    js,
    iife(function filmSeries() {
      // The weekly lunch with Ana too: they last met on 19 November.
      for (const key of ['mock-seed-sync', 'mock-seed-review', 'mock-seed-lunch']) {
        if (!mockSeries.has(key)) throw new Error(`no series ${key}`)
        dropMockSeries(key)
      }
    }),
  )
}

/** What the assistant suggests, everywhere it is shown: nothing, so no list
 *  of the roll call opens on a question and the count beside Assistant is
 *  not the demo's. */
function stageProposals(js) {
  must(js, '\nconst proposals = [', '', 'mock-proposals.ts')
  return append(js, 'proposals.length = 0')
}

// ── mock.ts: the Lantern artwork, as a blob the Feed and player can draw ──

function stageMock(js, cfg) {
  must(js, '\nconst BLOBS = {', '', 'mock.ts')
  return cfg.lantern ? append(js, `BLOBS['film-lantern'] = ${lit(cfg.lantern)}`) : js
}

// ── mock-feed.ts: Lantern, fictional newsletters, a reader's sources ─────

// The same show, episodes and lengths as the media group's Monday beat
// (media-stage.mjs), so Lantern reads the same wherever it is seen.
export const LANTERN = {
  show: 'Lantern',
  host: 'Clara Mendes',
  tagline: 'Old ideas for modern lives',
  site: 'https://lantern.example',
  episode: 'Seneca and the shortness of life',
  summary:
    'Life is long enough, Seneca wrote, if you know how to use it. Clara reads On the Shortness of Life and asks where our hours actually go.',
  durationMs: 41 * 60_000 + 12_000,
  others: {
    'st-18': ['Epictetus and what is up to us', 'A freed slave\u2019s handbook for a calm mind: what we can change, what we cannot, and the trouble with telling them apart.', 38 * 60_000 + 5_000],
    'st-19': ['Marcus Aurelius before dawn', 'An emperor\u2019s notes to himself, written by lamplight on campaign, and why they still read like a diary.', 36 * 60_000 + 40_000],
    'st-20': ['Epicurus and the art of enough', 'A garden outside Athens, a few friends and bread and water: the most misunderstood pleasure-seeker in philosophy.', 44 * 60_000 + 10_000],
  },
}

export const NEWSLETTER = {
  source: 'The Margin',
  sender: 'odile@themargin.example.com',
  author: 'Odile Brandt',
  title: 'Drawing the same tree for a year',
  summary:
    'Once a week, the same cork oak from the same bench. What changes when the subject stays still, and why the drawings got worse before they got better.',
}

/** Seneca's show notes, with the times the player reads its topics from. */
const SENECA_NOTES = [
  ['0:00', 'A letter to a friend who was always busy'],
  ['4:10', 'Why life only feels short'],
  ['12:30', 'Where our hours actually go'],
  ['36:05', 'Listeners\u2019 letters'],
]

function feedRestage(cfg) {
  // No filings of real companies.
  const results = sources.findIndex((s) => s.title === 'Company results')
  if (results >= 0) {
    const gone = sources[results].id
    sources.splice(results, 1)
    for (let i = stories.length - 1; i >= 0; i--) if (stories[i].sourceId === gone) stories.splice(i, 1)
  }
  const byId = new Map(sources.map((s) => [s.id, s]))
  const set = (id, patch) => byId.get(id) && Object.assign(byId.get(id), patch)
  // The show: Lantern, by Clara Mendes.
  set('src-slowhour', {
    title: cfg.lantern.show,
    siteUrl: cfg.lantern.site,
    kind: { type: 'web', url: `${cfg.lantern.site}/feed.xml` },
    icon: cfg.icon,
    podcast: { ...byId.get('src-slowhour').podcast, author: cfg.lantern.host, speed: 1, skipIntroS: 0 },
  })
  // A reader's sources rather than a programmer's.
  set('src-hn', { title: 'Paper & Ink', kind: { type: 'web', url: 'https://paperandink.example.com/feed.xml' }, siteUrl: 'https://paperandink.example.com' })
  set('src-shipyard', { title: 'Studio Notes', folder: 'Drawing', siteUrl: 'https://studionotes.example.com' })
  set('src-radio', { title: 'The Print Room', folder: 'Drawing', siteUrl: 'https://printroom.example.com' })
  set('src-download', { title: cfg.letter.source, kind: { type: 'mail', sender: cfg.letter.sender, name: cfg.letter.source }, images: true })
  set('src-algorithm', { title: 'Lisbon Letter', kind: { type: 'mail', sender: 'hello@lisbonletter.example.com', name: 'Lisbon Letter' } })
  set('src-tldr', { title: 'Small Print', kind: { type: 'mail', sender: 'editor@smallprint.example.com', name: 'Small Print' } })
  fetched.set('src-radio', { lastOk: new Date(Date.now() - 3600e3).toISOString(), lastError: null, nextAt: new Date(Date.now() + 3600e3).toISOString() })

  const st = new Map(stories.map((s) => [s.id, s]))
  const edit = (id, patch) => st.get(id) && Object.assign(st.get(id), patch)
  // Lantern's episodes (numbers as the seed has them, as in the Monday beat).
  edit('st-17', {
    title: cfg.lantern.episode,
    author: cfg.lantern.host,
    summary: cfg.lantern.summary,
    url: `${cfg.lantern.site}/41`,
    media: { ...st.get('st-17').media, durationMs: cfg.lantern.durationMs },
  })
  for (const [id, [title, summary, durationMs]] of Object.entries(cfg.lantern.others)) {
    edit(id, { title, summary, author: cfg.lantern.host, media: { ...st.get(id).media, durationMs } })
  }
  // The silent stand-in for the downloaded file is as long as the episode
  // says (capped at 20 min by mockPlayUrl).
  for (const id of ['st-17', 'st-18']) {
    const s = st.get(id)
    if (s?.files?.media) episodeFiles.set(s.files.media, { durationMs: s.media.durationMs })
  }
  for (const id of ['st-17', 'st-18', 'st-19', 'st-20']) bodies.set(id, showNotes(st.get(id)))
  // Paper & Ink, Studio Notes, The Print Room: drawing, not code.
  const blog = [
    ['st-9', 'A pocket sketchbook that fits in a coat', 'Eighty pages, a pencil in the spine, and why small paper makes you braver.', 'Hana Ito'],
    ['st-10', 'The case against the perfect line', 'Most good drawings are a hundred wrong lines and one that stayed.', 'Paulo Sá'],
    ['st-11', 'What are you drawing this winter?', 'Not what you think you should be drawing. The thing you cannot stop looking at.', 'Hana Ito'],
    ['st-12', 'Ten years of drawing for children', 'One studio, four publishers, and the month it nearly ended.', 'Paulo Sá'],
    ['st-13', 'Gouache, revisited', 'Five years after the first argument, what held up, and the one trap everybody finds.', 'Hana Ito'],
    ['st-14', 'Why is my ink always drying', 'A tour of five pens that were not doing what you thought they were.', 'Paulo Sá'],
    ['st-5', 'Notes on a faster sketch', 'We cut a cover rough from a day to an hour, and most of it was leaving things out.', 'Mei Okafor'],
    ['st-6', 'Redrawing a spread without losing the plot', 'The first version had three ideas and no room. Keeping one.', 'Mei Okafor'],
    ['st-7', 'The Tuesday the scanner lied', 'A colour profile that skipped a step, and the eleven-minute fix that took two days to believe.', 'Dara Lindqvist'],
    ['st-8', 'Small sketches, big wins', 'Thumbnails the size of a stamp, and why they decide everything.', 'Dara Lindqvist'],
    ['st-15', 'Linocut and the sound of the press', 'Why a hand-pulled print looks the way it does.', 'Hal'],
    ['st-16', 'Fixing a warped brayer', 'A warm oven, a heavy book and an evening.', 'Hal'],
  ]
  for (const [id, title, summary, author] of blog) edit(id, { title, summary, author, score: null, comments: null, discussionUrl: '', also: [] })
  // The newsletters.
  edit('st-23', { title: cfg.letter.title, summary: cfg.letter.summary, author: cfg.letter.author, read: false })
  // A weekly letter: last week's and the week before's issues, read.
  const back = (h) => new Date(Date.now() - h * 3600e3).toISOString()
  edit('st-24', { title: 'A sketchbook for every season', summary: 'Why one book a season beats one book a year, and the cheap paper that changed my mind.', author: cfg.letter.author, publishedAt: back(7 * 24 + 11), fetchedAt: back(7 * 24 + 11), read: true })
  edit('st-25', { title: 'The colour of December light', summary: 'Three greys, one ochre, and an afternoon by the river.', author: cfg.letter.author, publishedAt: back(14 * 24 + 11), fetchedAt: back(14 * 24 + 11), read: true })
  edit('st-26', { title: 'Lisbon Letter: the trams are back on the 28', summary: 'The hill line returns, a new bookshop in Graça, and the week ahead.', author: 'Lisbon Letter' })
  edit('st-27', { title: 'Lisbon Letter: markets, music and a lighthouse open day', summary: 'Five things to do this weekend, most of them free.', author: 'Lisbon Letter' })
  edit('st-28', { title: 'Small Print: picture books of the year', summary: 'Twelve books, three debuts, and one that made the whole office cry.', author: 'Small Print' })
  edit('st-29', { title: 'Small Print: the reissue nobody expected', summary: 'A forgotten 1962 picture book, back in print with its original colours.', author: 'Small Print' })
  edit('st-30', { title: 'Small Print: three studios worth a visit', summary: 'A letterpress in Porto, a bindery in Lisbon and a printer who still sets type by hand.', author: 'Small Print' })
  if (cfg.letterHtml) bodies.set('st-23', cfg.letterHtml)
}

function stageFeed(js, cfg) {
  const W = 'mock-feed.ts'
  // As the media group stages them: Seneca's own show notes, and Sam part-way
  // through Epictetus by the episode's own length.
  const list = '<ul><li>0:00 Opening, and what the week held</li><li>4:10 The main piece</li>` + `<li>(12:30) Listeners’ letters</li></ul>` + `<p>More at <a href="https://example.com/show">the show’s own page</a>. ` + `Music by a friend of the show.</p>`'
  const seneca = SENECA_NOTES.map(([t, what]) => `<li>${t} ${what}</li>`).join('')
  js = must(
    js,
    list,
    '<ul>${item.title.startsWith("Seneca") ? ' + lit(seneca) + ' : "<li>0:00 Opening, and what the week held</li><li>4:10 The main piece</li><li>36:05 Listeners’ letters</li>"}</ul><p>Music by a friend of the show.</p>`',
    W,
  )
  js = must(js, /positionMs: 3 \* MINUTE,(\s*)durationMs: 9 \* MINUTE,/, 'positionMs: 12 * MINUTE,$1durationMs: 38 * MINUTE + 5e3,', W)
  // Up Next leads with what is playing.
  js = must(js, /id: "st-18"(\s*\}, "show"\],\s*\[\{\s*type: "story",\s*)id: "st-17"/, 'id: "st-17"$1id: "st-18"', W)
  return append(js, iife(feedRestage, cfg))
}

// ── mock-money.ts: euros, Lisbon, fictional banks and shops ──────────────

const MONEY_SWAPS = [
  ['currency: "USD"', 'currency: "EUR"'],
  ['?? "USD"', '?? "EUR"'],
  ['"Summit Card Services"', '"Tejo Card"'],
  ['"Summit Rewards Visa Signature"', '"Tejo Rewards Card"'],
  ['"Summit Rewards Visa"', '"Rewards card"'],
  ['"Harbor Everyday Checking"', '"Caixa Tejo Current Account"'],
  ['"Everyday Checking"', '"Current account"'],
  ['"Harbor High-Yield Savings"', '"Caixa Tejo Savings"'],
  ['"High-Yield Savings"', '"Savings"'],
  ['"Harbor Bank"', '"Caixa Tejo"'],
  ['OAK STREET PROPERTIES RENT WEB PMT', 'RENDA ALFAMA LETTINGS'],
  ['OAK STREET PROPERTIES', 'ALFAMA LETTINGS'],
  ['ACME CORP PAYROLL PPD ID: 4410029381', 'TRF TINTA PRESS LDA ILLUSTRATION'],
  ['ACME CORP PAYROLL', 'TINTA PRESS LDA'],
  ['ONLINE TRANSFER TO SAV ...9310', 'TRANSFER TO SAVINGS'],
  ['ONLINE TRANSFER FROM CHK ...4821', 'TRANSFER FROM CURRENT'],
  ['IRONWORKS GYM MONTHLY', 'PISCINA DO BAIRRO MONTHLY'],
  ['IRONWORKS GYM', 'PISCINA DO BAIRRO'],
  ['CITY POWER & LIGHT AUTOPAY', 'LUZ DO TEJO ENERGIA'],
  ['CITY POWER & LIGHT', 'LUZ DO TEJO'],
  ['`AMAZON MKTPL*${code}`', '`PAPELARIA DO FAROLIM*${code}`'],
  ['`AMAZON MKTPL*${code} AMZN.COM/BILL WA`', '`PAPELARIA DO FAROLIM*${code} LISBOA`'],
  ['AMAZON MKTPL*REFUND AMZN.COM/BILL WA', 'PAPELARIA DO FAROLIM REFUND LISBOA'],
  ['AMAZON MKTPL*REFUND', 'PAPELARIA DO FAROLIM REFUND'],
  ['NETFLIX.COM 866-579-7172 CA', 'CINEMATECA+ MONTHLY'],
  ['NETFLIX.COM', 'CINEMATECA+'],
  ['payeeOverride: "Netflix"', 'payeeOverride: "Cinemateca+"'],
  ['VENMO *J RIVERA PAYMENT', 'TRF JOANA RIBEIRO'],
  ['payee: "VENMO"', 'payee: "TRF JOANA RIBEIRO"'],
  ['"Jamie Rivera"', '"Joana Ribeiro"'],
  ['NORTHWIND MOBILE WIRELESS BILL', 'NORTHWIND MÓVEL'],
  ['NORTHWIND MOBILE', 'NORTHWIND MÓVEL'],
  ['SPOTIFY USA 877-778-1161 NY', 'ESTÚDIO SONORO MONTHLY'],
  ['SPOTIFY USA', 'ESTÚDIO SONORO'],
  ['ZELLE FROM M CHEN ON 18 DINNER SPLIT', 'TRF DE MIGUEL COSTA JANTAR'],
  ['ZELLE FROM M CHEN', 'TRF DE MIGUEL COSTA'],
  ['SUMMIT CARD PAYMENT ONLINE PMT', 'TEJO CARD PAYMENT'],
  ['SUMMIT CARD PAYMENT', 'TEJO CARD PAYMENT'],
  ['ATM WITHDRAWAL 4821 MAIN ST', 'MULTIBANCO LEVANTAMENTO'],
  ['ATM WITHDRAWAL', 'CASH WITHDRAWAL'],
  ['GREENLEAF MARKET #114', 'MERCEARIA DA GRAÇA'],
  ['GREENLEAF MARKET', 'MERCEARIA DA GRAÇA'],
  ['"PHO 88"', '"TASCA DO ZÉ"'],
  ['"THE CORNER DINER"', '"O CANTINHO"'],
  ['LUCIA\'S TRATTORIA', 'CERVEJARIA DA ESQUINA'],
  ['BLUE BOTTLE COFFEE #23', 'CAFÉ DA PRAÇA'],
  ['BLUE BOTTLE COFFEE', 'CAFÉ DA PRAÇA'],
  ['SHELL OIL 57392', 'POSTO TEJO 57392'],
  ['UBER *TRIP HELP.UBER.COM CA', 'TÁXI LISBOA'],
  ['UBER *TRIP', 'TÁXI LISBOA'],
]

function stageMoney(js) {
  const W = 'mock-money.ts'
  for (const [a, b] of MONEY_SWAPS) js = must(js, a, b, W)
  // The card that wants signing in again: signed in.
  js = must(js, /lastError: "The bank asked for you to sign in again.",\s+needsLogin: true,/, 'lastError: null, needsLogin: false,', W)
  return js
}

// ── mock-screentime.ts: an illustrator's apps ────────────────────────────

const THINGS = `[
  app("app.linework", "Linework", ["Chapter 4 — harbour.lw", "Chapter 4 — lighthouse.lw", "Cover — rough 2.lw"], 20, 80, { work: 10, evening: 1.5, weekend: 1 }),
  app("app.spreads", "Spreads", ["The Keeper's Daughter — spreads", "Tide poster"], 10, 40, { work: 4, evening: 0.5 }, "desktop"),
  app("jatayu", "Jatayu", ["Journal", "Mail", "Tasks", "Calendar"], 3, 20, { work: 3, morning: 3, evening: 3, weekend: 2 }),
  app("org.gnome.Nautilus", "Files", ["The Keeper's Daughter", "Pictures", "Scans"], 1, 5, { work: 1.5, evening: 0.5, weekend: 0.5 }),
  app("app.scanner", "Scanner", ["Sketchbook scans"], 3, 12, { work: 1.5 }, "desktop"),
  app("app.calls", "Video calls", ["Call with Marta", "Call with Ana"], 20, 50, { work: 1 }),
  app("app.messages", "Messages", ["Ana Ferreira", "Mum", "Sailing club"], 2, 8, { work: 2, morning: 1, evening: 2, weekend: 2 }),
  app("app.music", "Music", ["Morning playlist"], 1, 4, { work: 1, evening: 1, weekend: 1 }),
  app("org.gnome.Settings", "Settings", ["Displays", "Sound", "Wi-Fi"], 1, 3, { work: 0.3, evening: 0.3, weekend: 0.3 }),
  site("tintapress.example", ["Proofs — Tinta Press", "Schedule — Tinta Press"], 3, 15, { work: 4, morning: 0.5 }),
  site("ferreira.example", ["Ana Ferreira — Studio"], 2, 10, { work: 2, evening: 0.5 }),
  site("refshelf.example", ["Reference: harbour boats", "Reference: lighthouses"], 4, 25, { work: 5, evening: 1, weekend: 1 }),
  site("lisbonletter.example", ["Lisbon Letter"], 2, 8, { morning: 3, weekend: 1 }),
  site("tides.example", ["Tide table — Cascais"], 1, 4, { morning: 1.5, weekend: 2 }),
  site("longwatch.example", ["Longwatch"], 30, 90, { evening: 3, weekend: 2.5 }),
  site("farolim.example", ["Papelaria do Farolim — papers"], 3, 12, { evening: 1, weekend: 1 }),
  site("themargin.example", ["The Margin"], 3, 10, { morning: 2, evening: 1 }),
  site("maps.example", ["Map — Cabo Raso"], 2, 6, { weekend: 1.5, evening: 0.5 }),
]`

function stageScreentime(js) {
  const W = 'mock-screentime.ts'
  // Time on sites is added up by registrable name, so here each is a name of
  // its own under .example: under example.com they would all be one site.
  for (const [, host] of THINGS.matchAll(/site\("([^"]+)"/g)) if (!/^[\w-]+\.example$/.test(host)) throw new Error(`film stage: ${host} is not a site of its own that nobody can own`)
  js = replaceConst(js, 'THINGS', THINGS, W)
  js = must(js, 'browserName: "Firefox"', 'browserName: "Browser"', W)
  js = must(js, 'browserName: "Google Chrome"', 'browserName: "Browser"', W)
  js = must(js, 'siteApp: "Firefox"', 'siteApp: "Browser"', W)
  js = must(js, 'siteApp: "Chrome"', 'siteApp: "Browser"', W)
  js = must(js, 'firefox: "Firefox"', 'firefox: "Browser"', W)
  js = must(js, '"google-chrome": "Google Chrome"', '"google-chrome": "Browser"', W)
  // Suggested categories for the new apps and sites.
  js = must(js, '\nconst SUGGEST = {', '\nconst SUGGEST = {\n\t"app:app.linework": "work",\n\t"app:app.spreads": "work",\n\t"app:app.scanner": "work",\n\t"app:app.calls": "communication",\n\t"app:app.messages": "communication",\n\t"app:app.music": "entertainment",\n\t"site:tintapress.example": "work",\n\t"site:ferreira.example": "work",\n\t"site:refshelf.example": "work",\n\t"site:lisbonletter.example": "news",\n\t"site:themargin.example": "learning",\n\t"site:tides.example": "utilities",\n\t"site:longwatch.example": "entertainment",\n\t"site:farolim.example": "utilities",\n\t"site:maps.example": "utilities",', W)
  for (const [, host] of THINGS.matchAll(/site\("([^"]+)"/g)) must(js, `"site:${host}":`, `"site:${host}":`, W)
  return js
}

// ── mock-meetings.ts: no stuck recordings; a hook for a transcript ───────

function stageMeetings(js) {
  const W = 'mock-meetings.ts'
  js = must(js, '\nlet recordings = [', '\nlet recordings = [].concat([', W)
  // Close the concat after the literal: find the end of the array.
  const at = js.indexOf('\nlet recordings = [].concat(')
  const open = js.indexOf('[', at + '\nlet recordings = [].concat('.length)
  const end = closing(js, open)
  js = js.slice(0, end) + ').filter((r) => r.id === "rec-done")' + js.slice(end)
  // The finished seed note: a call with Sam's agent, not an office's design sync.
  js = append(
    js,
    iife(function filmDoneNote() {
      const p = (text) => ({ type: 'paragraph', content: [{ type: 'text', text }] })
      const h = (text) => ({ type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text }] })
      doneNote.title = 'Call with Priya'
      doneNote.body = {
        type: 'doc',
        content: [
          h('The Bologna book fair'),
          p('Priya will take six of the new pages to Bologna in April; two publishers have asked to see more.'),
          h('Next steps'),
          p('Sam: choose six pages for Priya, by Friday.'),
        ],
      }
    }),
  )
  js = append(
    js,
    `globalThis.__filmMeetings = { setTranscript: (noteId, t) => transcripts.set(noteId, t), transcripts, recordings: () => recordings, setRecordings: (r) => { recordings = r } }`,
  )
  return js
}

// ── mock-files.ts: a hook to add Sam's own files ─────────────────────────

function stageFiles(js) {
  js = append(
    js,
    `globalThis.__filmFiles = {
      add(list) {
        // The seed's lost original, and its warning in the list beside.
        const s = db()
        s.files = s.files.filter((f) => f.status.state !== 'missing')
        const out = []
        for (const it of list) {
          const f = addFile(it.name, it.size ?? 240000, { origin: 'files', dir: it.dir })
          if (it.svg) { f.media = { width: it.w, height: it.h }; made.set(f.id, it.svg) }
          if (it.text !== undefined) writtenTexts.set(f.id, it.text)
          if (it.at) { f.addedAt = it.at; f.modifiedAt = it.at; f.updatedAt = it.at }
          out.push(f.id)
        }
        return out
      },
      files: () => db().files,
    }`,
  )
  return js
}

// ── mock-documents.ts: what is written in Sam's PDF, for the search ──────

/**
 * What the app would have read out of Manuscript.pdf: `chapters`, each
 * `{ title, page, lines: [[page, words]] }`. The mock reads one sample line out
 * of every PDF; the search, its rows and the page beside each are its own.
 */
function stageDocuments(js, chapters) {
  const W = 'mock-documents.ts'
  must(js, '\nfunction documentOf(', '', W)
  must(js, '\nfunction lay(', '', W)
  return append(js, iife(function filmManuscript(chapters) {
    const was = documentOf
    let made = null
    documentOf = (file) => {
      if (file.name !== 'Manuscript.pdf') return was(file)
      if (made) return made
      const out = lay('pdf', { ...NO_META, title: 'The Keeper\u2019s Daughter', authors: ['Lena Hart'], language: 'en' }, chapters.map((c) => [h(1, c.title), ...c.lines.map(([, words]) => p(words))]), chapters.map(() => ''))
      const pages = chapters.flatMap((c) => [c.page, ...c.lines.map(([page]) => page)])
      out.blocks.forEach((b, i) => Object.assign(b, { page: pages[i], html: '' }))
      for (const s of out.sections) s.page = out.blocks[s.block].page
      out.pages = pages.at(-1)
      out.chapters = []
      return (made = out)
    }
  }, chapters))
}

// ── mock-health.ts: a well person's record. The seed's persona has two
//    conditions, their medicines and a glucose monitor, none of them Sam's
//    (and a launch film shows no diagnoses); devices named plainly ─────────

function stageHealth(js) {
  const W = 'mock-health.ts'
  js = must(js, 'const WATCH = "Sam\'s Apple Watch"', 'const WATCH = "Watch"', W)
  js = must(js, 'const PHONE = "iPhone"', 'const PHONE = "Phone"', W)
  js = must(js, 'const DEXCOM = "Dexcom G7"', 'const DEXCOM = "Sensor"', W)
  js = must(js, 'name: "Sam\'s iPhone"', 'name: "Sam\'s phone"', W)
  js = must(js, 'name: "Apple Health export"', 'name: "Health export"', W)
  js = must(js, '\tbuildGlucose();\n', '', W)
  js = must(
    js,
    /\tbuildCare\(\);\n/,
    '\tbuildCare();\n\tconditions = []; medications = []; doses = []; labs = []; documents = []; allergies = [];\n',
    W,
  )
  return js
}

// ── mock-jobs.ts: Sam lives in Lisbon, so the trip being planned is Porto ─

function stageJobs(js) {
  const W = 'mock-jobs.ts'
  js = must(js, 'Alfama is livelier', 'Ribeira is livelier', W)
  js = must(js, 'Lisbon', 'Porto', W)
  // Sam has looked at what they did (the long one would count as new again
  // with every step it takes).
  must(js, '\nexport function mockUnseenJobs() {', '', W)
  return append(js, 'mockUnseenJobs = () => 0')
}

/**
 * The module transforms by file name (in /src/lib/mock/), for `cfg`: see
 * stageWorld. TRANSFORMS is the same with nothing in it: what the other groups
 * put under their own.
 */
const transforms = (cfg) => ({
  'mock-mail.ts': stageMail,
  'mock-db.ts': stageDb,
  'mock-calendar.ts': stageCalendar,
  'mock-proposals.ts': stageProposals,
  'mock.ts': (js) => stageMock(js, cfg),
  'mock-feed.ts': (js) => stageFeed(js, { lantern: LANTERN, letter: NEWSLETTER, icon: cfg.lantern ? 'film-lantern' : null, letterHtml: cfg.letterHtml ?? null }),
  'mock-money.ts': stageMoney,
  'mock-screentime.ts': stageScreentime,
  'mock-meetings.ts': stageMeetings,
  'mock-files.ts': stageFiles,
  'mock-jobs.ts': stageJobs,
  'mock-health.ts': stageHealth,
  ...(cfg.manuscript ? { 'mock-documents.ts': (js) => stageDocuments(js, cfg.manuscript) } : {}),
  ...(cfg.book ? { 'mock-documents.ts': (js) => cfg.book.reduce((was, [from, to]) => must(was, from, to, 'mock-documents.ts'), js) } : {}),
})
export const TRANSFORMS = transforms({})

/**
 * Register every rewrite on `context`; call checkStage(context) once the app
 * is up. cfg: { lantern: dataUrl of the show artwork, letterHtml: the
 * newsletter issue's body, manuscript: the words in Manuscript.pdf, book: the
 * edits that put the novel's own words in the reader (media-book.mjs) }.
 */
export async function stageWorld(context, cfg = {}) {
  const edits = transforms(cfg)
  asked.set(context, Object.keys(edits))
  for (const [file, edit] of Object.entries(edits)) await rewrite(context, file, edit)
}

export { chromium }
