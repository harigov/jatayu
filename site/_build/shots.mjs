#!/usr/bin/env node
// Every picture of the app on the site: the real interface with Sam
// Weatherby's week in it, in Paper and in Ink.
//
//   node site/_build/shots.mjs                  all of them, into assets/shots/
//   node site/_build/shots.mjs app-mail home    only these, in light, dark and on a phone
//   node site/_build/shots.mjs app-mail-dark    only that file
//   node site/_build/shots.mjs --out=/tmp/x     somewhere else, to look first
//
// Needs Node 24, Google Chrome, cwebp, launch/video's node_modules, and a copy
// of the interface at JL_URL (http://127.0.0.1:5461): see "The app that is
// filmed" in launch/video/lessons/README.md. Who Sam is, and what is true of
// them, is in launch/video/capture/sam/README.md.
//
// A picture is drawn at the size it is shown at, twice as sharp, so a word in
// it is as large on the page as it is in the app. What a phone shows is a
// phone's own screen (`-phone`), not a window made small.

import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const SITE = join(import.meta.dirname, '..')
const CAPTURE = join(SITE, '../launch/video/capture')
const { done } = await import(join(CAPTURE, 'lib.mjs'))
const { openWorld } = await import(join(CAPTURE, 'world.mjs'))
const { openDesk } = await import(join(CAPTURE, 'desk.mjs'))

const args = process.argv.slice(2)
const flag = (name) => args.find((a) => a.startsWith(`--${name}=`))?.split('=')[1]
const only = args.filter((a) => !a.startsWith('--'))
const OUT = flag('out') ?? join(SITE, 'assets/shots')
const QUALITY = flag('quality') ?? '80'

// The window's own frame: the app bar down the left, the strip along the top.
const BAR = 80
const TOP = 48
/** The pane beside the home page's list of apps. */
const PANE = { w: 762, h: 640 }
/** The pictures beside the hours of the day. */
const LOOK = 632
/** A phone's screen, without the bar of apps at its foot. */
const PHONE = { w: 393, h: 852, crop: 560 }

const thread = (id) => `button[data-thread="${id}"]`
const press = (page, name, o = {}) => page.getByRole('button', { name, ...o }).first().click()
/** Run in the page: `fn(store, arg)`, on one of the app's own stores. */
const on = (page, file, name, fn, arg) => page.evaluate(async ([file, name, fn, arg]) => {
  const store = (await window.__jl.mod(file))[name]
  return await new Function('store', 'arg', `return (${fn})(store, arg)`)(store, arg)
}, [file, name, String(fn), arg])
/** The app's own sidebar out of the way, where the pane is for what is in it. */
const fold = (page) => on(page, '/src/lib/shell/sidebar.svelte.ts', 'sidebar', async (sidebar) => {
  const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
  if (!sidebar.folded(app.section)) sidebar.toggle(app.section)
})
/** What is being read, down to its end, where the app leaves room under the
 *  last line for Jatayu's round button. Anywhere else the button is on a word. */
const toEnd = async (page, short = 0) => {
  await page.evaluate((short) => {
    const panes = [...document.querySelectorAll('*')].filter((e) => e.scrollHeight > e.clientHeight + 20 && /auto|scroll/.test(getComputedStyle(e).overflowY))
    const right = panes.sort((a, b) => b.getBoundingClientRect().left - a.getBoundingClientRect().left)[0]
    right.scrollTop = right.scrollHeight - right.clientHeight - short
  }, short)
  await page.waitForTimeout(500)
}
/** Home without the list of what Jatayu suggests, which the pictures are not about. */
const answered = (page) => page.locator('section.attention button[aria-expanded="true"]').first().click()

/** A minute before the call at four, which is when Jatayu offers
 *  (crates/jatayu-service/src/meeting/watch.rs): what the shell sends the card
 *  in the corner (crates/jatayu-app/src/offers/card.rs), with Sam's own call in it. */
const YUKI = { name: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', status: 'accepted', organizer: false, you: false }
const CALL = {
  id: 'event:c-studio:ev-call-yuki', owner: 'meeting', kind: 'meeting', tone: 'neutral',
  kicker: 'Meeting · in 1 min', title: 'Call with Yuki', meter: false, busy: false,
  blocks: [
    { type: 'event', title: 'Call with Yuki', when: '16:00–16:30', date: 'Today', calendar: 'Studio', people: [YUKI] },
    { type: 'people', heading: 'Who’s coming', folded: false, people: [{ ...YUKI, detail: 'Book designer; you last met on November 25' }] },
    { type: 'text', text: 'Confirm the dates for chapter five.', folded: false },
    { type: 'list', heading: 'To raise', folded: false, items: [{ text: 'Is 12 mm still right for the spine?', detail: 'with Yuki', check: { action: 'done:task-spine', done: false } }] },
    { type: 'list', heading: 'Worth covering', folded: false, items: [{ text: 'Yuki says there is no rush on chapter five before the holidays' }] },
  ],
  actions: [
    { id: 'take', label: 'Start recording', primary: true, danger: false, icon: 'mic' },
    { id: 'notNow', label: 'Not now', primary: false, danger: false, icon: 'close' },
  ],
}

/** What Sam is at work on when the card comes, in some other app. */
const PIER = `<svg viewBox="0 0 420 280" width="420" height="280" preserveAspectRatio="xMidYMid slice"><rect width="420" height="280" fill="#23304f"/><rect y="150" width="420" height="130" fill="#182440"/><path d="M0 128q70-18 150-4t150-6 120 2v34H0Z" fill="#33446b" opacity=".7"/><path d="M0 214 300 176v10L0 232Z" fill="#0f172b"/><path d="M60 220v60M140 210v70M220 200v80M286 190v80" stroke="#0f172b" stroke-width="7"/><circle cx="284" cy="136" r="54" fill="#f4bf63" opacity=".16"/><circle cx="284" cy="136" r="30" fill="#f4bf63" opacity=".28"/><rect x="275" y="122" width="18" height="26" rx="3" fill="#f9d98c"/><path d="M272 122h24l-12-11Zm12 26v30" stroke="#0f172b" stroke-width="4" fill="#0f172b"/><path d="M266 206h38M258 220h52M270 234h30M262 248h44" stroke="#f4bf63" stroke-width="4" stroke-linecap="round" opacity=".7"/></svg>`

/**
 * What each picture is of.
 * section: the app; go(page, phone): what is done before the picture;
 * wait: ms for it to be ready; w, h: its size where it is shown;
 * phone: take a phone's screen too, phoneH its height ('only': no window);
 * at(page, phone): where it is cut out, if not under the window's frame.
 */
const SHOTS = {
  home: { section: 'overview', wait: 5000, w: 1280, h: 720, dpr: 1.75, at: () => ({ x: 0, y: 0 }), go: answered },

  'app-overview': { section: 'overview', wait: 5000, phone: true, go: answered },
  'app-mail': {
    section: 'mail', phone: true,
    go: async (page, phone) => {
      if (phone) return
      await fold(page)
      await page.locator(thread('th-cover')).click()
      await page.waitForTimeout(1800)
      await toEnd(page, 16)
    },
  },
  'app-calendar': {
    section: 'calendar', phone: true,
    go: async (page, phone) => {
      if (phone) return
      await fold(page)
      await on(page, '/src/lib/calendar/calendar.svelte.ts', 'calendar', (c) => { if (!c.railFolded) c.toggleRail() })
    },
  },
  'app-todo': { section: 'todo', phone: true, go: (page) => on(page, '/src/lib/todo/todo.svelte.ts', 'todo', (todo) => todo.setScope({ kind: 'project', id: 'proj-lantern' })) },
  // A little wider, so the note’s whole title is in it.
  'app-notes': { section: 'notes', phone: true, w: 847, h: 711, dpr: 1.8, view: { width: 847 + BAR, height: 711 + TOP }, go: async (page, phone) => { if (!phone) await page.getByText('Light at the end of the pier').first().click() } },
  'app-journal': { section: 'journal', phone: true, go: async (page, phone) => { if (!phone) await fold(page) } },
  'app-library': { section: 'library', phone: true },
  'app-feed': {
    section: 'feed', phone: true,
    go: async (page, phone) => {
      if (phone) return
      await fold(page)
      await page.getByText('Why the last hour of light').first().click()
      await page.waitForTimeout(1200)
    },
  },
  'app-files': { section: 'files', phone: true, go: async (page) => { await on(page, '/src/lib/files/files.svelte.ts', 'files', (files) => files.setView('albums')); await page.waitForTimeout(3000) } },
  'app-health': { section: 'health', wait: 9000, phone: true },
  'app-money': { section: 'money', wait: 4500, phone: true },
  'app-screentime': { section: 'screentime', wait: 4500, phone: true, now: '2026-12-11T18:30:00Z', go: async (page, phone) => { if (!phone) await page.getByText('Week', { exact: true }).first().click() } },
  'app-practice': {
    section: 'practice', phone: true,
    go: async (page) => {
      // Sam keeps it switched off, as a new vault does.
      await on(page, '/src/lib/state.svelte.ts', 'app', (app) => {
        app.setup.appsOff = app.setup.appsOff.filter((a) => a !== 'practice')
        app.setSection('practice')
      })
      await page.waitForTimeout(2500)
      await page.getByText('Portuguese verbs').first().click()
      await page.waitForTimeout(1200)
    },
  },

  // The hours of the day.
  // Behind the call: the whole of a phone's screen, at half past five.
  'phone-home': { section: 'overview', wait: 5000, now: '2026-12-07T17:30:00Z', phone: 'only', phoneH: 786, go: answered },
  'day-brief': {
    section: 'overview', wait: 5000, w: LOOK, h: 478, phone: true, phoneH: 508, view: { width: LOOK + BAR, height: 900 },
    go: async (page) => {
      await press(page, 'Read', { exact: true })
      await page.waitForTimeout(1800)
      // Its first line under the bar.
      await page.evaluate(() => {
        const line = [...document.querySelectorAll('*')].find((e) => !e.children.length && /^Good morning/.test(e.textContent))
        line.scrollIntoView({ block: 'start' })
        let box = line.parentElement
        while (box.scrollTop === 0 && box.parentElement) box = box.parentElement
        box.scrollTop -= 70
      })
      await page.waitForTimeout(400)
    },
    at: async (page, phone) => {
      const line = await page.getByText(/^Good morning/).first().boundingBox()
      return { x: phone ? 0 : BAR, y: Math.max(phone ? 0 : TOP, line.y - 52) }
    },
  },
  'day-draft': {
    section: 'mail', w: LOOK, h: 468, phone: true, phoneH: 330, view: { width: 1100, height: 860 },
    go: async (page, phone) => {
      if (!phone) await fold(page)
      await page.locator(thread('th-stall')).click()
      await page.waitForTimeout(1500)
      await press(page, 'Write a reply with Jatayu')
      await page.getByPlaceholder(/What should it say/).fill('yes, and ask what time I can set up')
      await page.keyboard.press('Enter')
      await page.waitForFunction(() => /should I bring my own table/.test(document.body.innerText + [...document.querySelectorAll('textarea')].map((t) => t.value)))
      await page.waitForTimeout(600)
      if (!phone) await page.getByRole('button', { name: 'Send', exact: true }).first().scrollIntoViewIfNeeded()
      await page.waitForTimeout(500)
    },
    // The foot of the conversation, with Send at the bottom.
    at: async (page, phone) => {
      if (phone) return { x: 0, y: 0 }
      const send = await page.getByRole('button', { name: 'Send', exact: true }).first().boundingBox()
      return { x: 1100 - LOOK, y: Math.max(TOP, send.y + send.height + 18 - 468) }
    },
  },
  'day-meeting': {
    desk: async (d, theme) => {
      if (theme === 'dark') await d.page.addStyleTag({ content: 'html, iframe { color-scheme: dark !important } body { background: radial-gradient(90% 80% at 82% -8%, #2c3350 0%, transparent 60%), #16171f !important } .bar { background: rgb(255 255 255 / 0.06) !important; color: #d9d8e2 !important } .w { background: #1b1b21 !important } .w > header { background: #24242b !important; color: #b3b1bd !important; border-color: rgb(255 255 255 / 0.08) !important } .w > header i { background: #45454f !important }' })
      await d.win('drawing', { title: 'Spread 11', x: 560, y: 130, w: 420, h: 320, kind: '', html: PIER })
      await d.panel([CALL])
    },
    now: '2026-12-07T15:59:00Z', w: LOOK, h: 560, phone: true, phoneH: 530,
    at: (page, phone) => (phone ? { x: 1280 - 404, y: 30 } : { x: 1280 - LOOK, y: 0 }),
  },
  'day-reader': {
    section: 'files', now: '2026-12-07T21:30:00Z', w: 760, h: 432, phone: true, phoneH: 340, view: { width: 760 + BAR, height: 760 },
    go: async (page, phone) => {
      if (!phone) await fold(page)
      await on(page, '/src/lib/reader/reader.svelte.ts', 'reader', (reader) => reader.openFile('file-letters'))
      await page.waitForTimeout(2500)
      if (!phone) await press(page, 'Hide this pane').catch(() => {})
      await press(page, 'Ask about this document')
      await page.waitForTimeout(1200)
      await on(page, '/src/lib/assistant/agent.svelte.ts', 'agent', (agent, { ask, answer }) => {
        agent.turns.splice(0)
        agent.beginSpoken(ask)
        agent.applySpoken({ type: 'started', messageId: 'said' })
        agent.applySpoken({ type: 'delta', text: answer })
        agent.applySpoken({ type: 'finished', messageId: 'said' })
        // The clock stands still, so say that the cheer is over.
        const turn = agent.turns.at(-1)
        turn.startedAt -= 60_000
        turn.endedAt -= 60_000
      }, {
        ask: 'What is he asking Lucilius to do?',
        answer: 'To guard his time as if it were money. Some hours are taken from us and some slip away, and the worst loss is the careless kind (Letter 1).\n\nHis advice is to “hold every hour in your grasp”: finish today’s work, and you depend less on tomorrow’s.',
      })
      await page.waitForTimeout(2500)
    },
  },
}

const tmp = mkdtempSync(join(tmpdir(), 'jatayu-shots-'))
mkdirSync(OUT, { recursive: true })

const named = (name, s, theme, phone) => `${name}${phone && s.phone !== 'only' ? '-phone' : ''}${theme === 'dark' ? '-dark' : ''}`

async function take(name, s, theme, phone) {
  const file = named(name, s, theme, phone)
  const w = phone ? PHONE.w : (s.w ?? PANE.w)
  const h = phone ? (s.phoneH ?? PHONE.crop) : (s.h ?? PANE.h)
  const world = s.desk
    ? await openDesk({ theme, dpr: 2, now: s.now, clock: '' })
    : await openWorld({
        section: s.section,
        theme,
        now: s.now,
        dpr: phone ? 2 : (s.dpr ?? 2),
        mobile: phone,
        viewport: phone ? { width: PHONE.w, height: s.phone === 'only' ? s.phoneH : PHONE.h } : s.view ?? (s.w ? { width: s.w, height: s.h } : { width: w + BAR, height: h + TOP }),
        ...s.open,
      })
  const { page } = world
  page.setDefaultTimeout(30000)
  try {
    // Something to read is there, and has had time to settle.
    if (!s.desk) await page.waitForFunction((n) => document.body.innerText.length > n, phone ? 90 : 200, { timeout: 150000 })
    await page.waitForTimeout(s.wait ?? 3000)
    if (s.desk) await s.desk(world, theme)
    await s.go?.(page, phone)
    await page.mouse.move(2, 2)
    await page.waitForTimeout(700)
    const at = (await s.at?.(page, phone)) ?? (phone ? { x: 0, y: 0 } : { x: BAR, y: TOP })
    const png = join(tmp, `${file}.png`)
    await page.screenshot({ path: png, clip: { width: w, height: h, ...at }, animations: 'disabled', caret: 'hide', timeout: 90000 })
    const out = join(OUT, `${file}.webp`)
    execFileSync('cwebp', ['-quiet', '-q', QUALITY, '-m', '6', '-sharp_yuv', png, '-o', out])
    console.log(`${file.padEnd(28)} ${String(Math.round(statSync(out).size / 1024)).padStart(4)} KB${world.errors.length ? `  page errors: ${world.errors[0]}` : ''}`)
  } catch (e) {
    console.log(`${file.padEnd(28)} failed: ${e.message.split('\n')[0]}`)
    process.exitCode = 1
  } finally {
    await (world.close?.() ?? page.context().close())
  }
}

const todo = Object.entries(SHOTS)
  .flatMap(([name, s]) => ['light', 'dark'].flatMap((theme) => [false, true].map((phone) => [name, s, theme, phone])))
  .filter(([, s, , phone]) => (phone ? s.phone : s.phone !== 'only'))
  .filter(([name, s, theme, phone]) => !only.length || only.includes(name) || only.includes(named(name, s, theme, phone)))
  .filter(([, , theme]) => !flag('theme') || theme === flag('theme'))
await Promise.all(Array.from({ length: Number(flag('jobs') ?? 3) }, async () => {
  for (let t; (t = todo.shift()); ) await take(...t)
}))
await done()
rmSync(tmp, { recursive: true, force: true })
