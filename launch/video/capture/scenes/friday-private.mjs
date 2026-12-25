// Scene `private`: Home on Friday evening, a click on Lock at the foot of the
// app bar, the lock screen ("Jatayu is locked"), the password typed, Unlock,
// "Unlocking…", and Home back.
//
// Viewport 1536x960 rather than lib's 1440x900: the same 16:10 shape, with
// room under Home's cards.

import { settle } from '../lib.mjs'
import { box, centre, filmClock, frames, openStaged, PASSWORD, path, still } from './friday-stage.mjs'
import { INTRODUCED, layoutPrefs, refreshStores, stage } from './opening-stage.mjs'
import { FRIDAY_EVENTS, FRIDAY_GLANCE, FRIDAY_TASKS, LISBON_FRIDAY, fridayBrief } from './friday-words.mjs'

const VIEWPORT = { width: 1536, height: 960 }
const LOCK = 'button.barbtn[data-shortcut="vault:lock-all"]'
const FIELD = '.lock input[type=password]'
const UNLOCK = '.lock button[type=submit]'

/** Home as Sam arranged it, the same cards the film opens on. */
const HOME = layoutPrefs([
  ['brief', 'large'],
  ['todayEvents', 'small'],
  ['todayTasks', 'small'],
  ['weather', 'small'],
  ['healthSleep', 'large'],
])

export async function privateScene(add) {
  const scene = 'private'
  const { page, errors, close } = await openStaged({
    day: '2026-12-11T18:09:00Z',
    section: 'journal',
    viewport: VIEWPORT,
    ticking: true,
    prefs: { ...HOME, 'jatayu:assistant-open': '0', 'jatayu.sidebar.folded': '[]' },
  })
  if (!INTRODUCED.includes('brief')) throw new Error('opening-stage no longer introduces the brief')
  await stage(page, {
    events: FRIDAY_EVENTS,
    tasks: FRIDAY_TASKS,
    briefs: [{ id: 'run-film-fri', routineId: 'ro-brief', at: '2026-12-11T07:00:00Z', brief: fridayBrief() }],
    glance: { ...FRIDAY_GLANCE, tasksToday: 1, unreadMail: 1 },
    weather: LISBON_FRIDAY,
  })
  await refreshStores(page)
  await page.evaluate(async () => {
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    await app.setSection('overview')
    // The unlock waits for the film: a gate opened on a chosen frame, so the
    // button's own "Unlocking…" (deriving the key takes a moment on a real
    // machine) holds for a set number of frames.
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const unlock = api.unlock
    window.__jlGate = { open: null }
    api.unlock = async (...args) => {
      await new Promise((r) => (window.__jlGate.open = r))
      return unlock(...args)
    }
  })
  const home = async () => {
    for (const words of ['Dinner at Rui’s', 'Bring a bottle', 'asleep'])
      await page.locator('.slot:not(:has(.brief))', { hasText: words }).first().waitFor()
    await page.locator('.brief-headline').waitFor()
  }
  await home()
  await settle(page, 2500)
  const clock = await filmClock(page, '2026-12-11T18:10:00Z')
  await settle(page, 300)

  /** Let the page's own timers run (the mock answers after a moment) until `ready` holds. */
  const until = async (ready, what) => {
    for (let i = 0; i < 200; i++) {
      if (await page.evaluate(ready)) return
      await page.clock.runFor(20)
      await page.waitForTimeout(20)
    }
    throw new Error(`never came: ${what}`)
  }

  const lockBox = await box(page, LOCK)
  if (lockBox.y + lockBox.h > VIEWPORT.height) throw new Error(`Lock is not on screen: ${JSON.stringify(lockBox)}`)
  const homeMarks = { lockButton: lockBox, appBar: await box(page, 'nav'), brief: await box(page, '.slot:has(.brief)') }
  await still(page, scene, 'overview', { marks: homeMarks, note: 'Home, Friday 18:10, before locking.' })
  add({
    scene,
    name: 'overview',
    kind: 'still',
    shows: 'Home on Friday 11 December, 18:10: the day’s brief, dinner at Rui’s, a bottle to bring, the weather and last night, with Lock at the foot of the app bar',
    beat: 'Private: before the click on Lock, and the app back after Unlock',
    notes: '3072x1920: a 1536x960 window, the same 16:10 shape as the other scenes.',
  })

  // (a) The pointer travels to Lock and clicks it.
  const start = { x: 820, y: 520 }
  const travel = path(start, centre(lockBox), 25)
  const HOLD = 4
  const PRESS = HOLD + travel.length + 4
  let at = start
  await page.mouse.move(start.x, start.y)
  await frames(
    page,
    scene,
    'lock',
    PRESS + 24,
    async (i) => {
      const m = i - HOLD
      if (m >= 0 && m < travel.length) {
        at = travel[m]
        await page.mouse.move(at.x, at.y)
      }
      if (i === PRESS) await page.mouse.down()
      if (i === PRESS + 1) {
        await page.mouse.up()
        await until(() => !!document.querySelector('.lock input[type=password]'), 'the lock screen')
        await settle(page, 200)
      }
      return { cursor: { x: at.x, y: at.y, down: i === PRESS } }
    },
    {
      clock,
      before: homeMarks,
      note: `Pointer to Lock over ${HOLD}-${HOLD + travel.length - 1}, down at ${PRESS}, the lock screen from ${PRESS + 1}.`,
    },
  )
  add({
    scene,
    name: 'lock',
    kind: 'sequence',
    shows: 'The pointer goes to Lock at the foot of the app bar and clicks; the lock screen replaces the app',
    beat: 'Private: click Lock → the lock screen',
    notes: `Cursor track in index.json (down on frame ${PRESS}). Locking is at once in the app: one frame Home, the next the lock screen.`,
  })

  // (b) The lock screen alone.
  const lockMarks = {
    card: await box(page, '.lock .card'),
    mark: await box(page, '.lock .card .mark > *'),
    title: await box(page, '.lock .card h1'),
    line: await box(page, '.lock .card .sub'),
    passwordField: await box(page, FIELD),
    unlockButton: await box(page, UNLOCK),
  }
  await still(page, scene, 'lock-screen', { marks: lockMarks, note: 'The lock screen. The mock’s own hint of its password is hidden.' })
  add({
    scene,
    name: 'lock-screen',
    kind: 'still',
    shows: 'The lock screen: the Jatayu mark, “Jatayu is locked”, “Enter your password to open it.”, an empty password field, Unlock',
    beat: 'Private: the lock screen, the lines under it',
    notes: 'The mock’s own hint of its password is hidden.',
  })

  // (c) The password, dot by dot, then Unlock, "Unlocking…", and Home back.
  const toButton = path(at, centre(lockMarks.unlockButton), 20)
  const TYPE_FROM = 4
  const PER_CHAR = 2
  const MOVE_FROM = TYPE_FROM + PASSWORD.length * PER_CHAR + 2
  const CLICK = MOVE_FROM + toButton.length + 3
  const OPEN = CLICK + 12
  await frames(
    page,
    scene,
    'unlock',
    OPEN + 24,
    async (i) => {
      const c = i - TYPE_FROM
      if (c >= 0 && c % PER_CHAR === 0 && c / PER_CHAR < PASSWORD.length) await page.keyboard.type(PASSWORD[c / PER_CHAR])
      const m = i - MOVE_FROM
      if (m >= 0 && m < toButton.length) {
        at = toButton[m]
        await page.mouse.move(at.x, at.y)
      }
      if (i === CLICK) await page.mouse.down()
      if (i === CLICK + 1) await page.mouse.up()
      if (i === OPEN) {
        await page.evaluate(() => window.__jlGate.open())
        await until(() => !!document.querySelector('.brief-headline') && document.body.innerText.includes('asleep'), 'Home, back')
        await settle(page, 600)
        await home()
      }
      return { cursor: { x: at.x, y: at.y, down: i === CLICK } }
    },
    {
      clock,
      marks: { appBar: 'nav', lockButton: LOCK },
      before: lockMarks,
      // what scenes/Private.tsx times itself by
      extra: { beats: { typeFrom: TYPE_FROM, typed: TYPE_FROM + (PASSWORD.length - 1) * PER_CHAR, move: MOVE_FROM, click: CLICK, open: OPEN } },
      note: `Typed over ${TYPE_FROM}-${TYPE_FROM + PASSWORD.length * PER_CHAR - 1}, pointer to Unlock from ${MOVE_FROM}, down at ${CLICK}, “Unlocking…” until ${OPEN}, Home from ${OPEN}.`,
    },
  )
  add({
    scene,
    name: 'unlock',
    kind: 'sequence',
    shows: 'The password goes in as dots, the pointer clicks Unlock, the button reads “Unlocking…”, Home returns',
    beat: 'Private: the password → Unlock',
    notes: `“Unlocking…” is held over ${CLICK + 1}-${OPEN - 1}: the real key takes a moment to derive, the mock answers in 40 ms. Unlocking goes straight back to the app, with no screen between.`,
  })

  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}
