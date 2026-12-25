// Get around fast: say what you want, go by letter, and the few keys that mean
// the same from app to app. What is staged is in capture/scenes/lesson-fast.mjs.

import { openDesk } from '../capture/desk.mjs'
import * as F from '../capture/scenes/lesson-fast.mjs'

let d
let shot

/** A piece of the window in the window's own shape. */
const part = (x, y, w) => ({ x, y, w, h: w * 0.625 })
const whole = { pad: 1, max: 2.4 }
/** The bar with its list under it, and with what is left of it, from the edge
 *  of the app bar on. */
const BAR = part(328, 0, 574)
const LEFT = part(80, 0, 834)
/** The bar by itself. */
const FIELD = { x: 462, y: 9, w: 436, h: 30 }
/** The same in Library, to the end of the third cover; and the three covers. */
const SHELVES = part(80, 0, 824)
const COVERS = part(328, 54, 572)
/** The same for the last run, a little wider; and the week from Tuesday on
 *  with what is open beside it, at the bar and further down. */
const LEFTER = part(80, 0, 1000)
const RIGHTER = part(357, 0, 923)
const AFTERNOON = part(357, 106, 923)
/** The stall's tasks, as wide as they are with one of them open; and the line
 *  a new one is typed on. */
const LIST = part(80, 40, 876)
const LINE = part(80, 99, 600)
/** Where Jatayu's window comes up on the desktop. */
const UP = { x: 206, y: 84, w: 1010 }

const row = (t, task) => t.page.locator('.row.list-row', { hasText: task }).first()
const thread = (id) => `button[data-thread="${id}"]`
const by = (t, name, o = {}) => t.page.getByRole('button', { name, ...o })
const option = (t, name) => t.page.getByRole('option', { name })

/** G, then a letter. The first G has run out by the time its picture is taken,
 *  so both are pressed again for the second. */
const go = async (t, letter, app, sign, on = [], see) => {
  await t.press('g', { label: 'Go to', on: on[0], settle: 120 })
  // The camera gets there as the app does.
  if (see) await cut(t, see, undefined, 10)
  await t.press(letter, {
    label: app,
    on: on[1],
    settle: 700,
    do: async () => {
      await t.wait(1300)
      await t.page.keyboard.press('g')
      await t.page.keyboard.press(letter)
      await t.page.locator(sign).first().waitFor({ timeout: 20000 })
    },
  })
}
/** The camera, there at once: for a picture just changed on the same word. Not
 *  `look`, which may take one more picture first and come a third of a second
 *  after the change. */
const cut = async (t, rect, on, dur = 2) => t.push({ kind: 'cam', rect: await t.rect(rect), ...whole, on, dur })
/** A ring with no picture of its own either, for the same reason. */
const ring = async (t, target, o) => t.push({ kind: 'mark', rect: await t.rect(target), pad: 6, ...o })
const bar = (t, on) => t.press('Control+k', { keys: ['Ctrl', 'K'], on, settle: 350 })
/** Type over what the bar holds. */
const retype = async (t, text, o) => {
  await t.page.keyboard.press('Control+a')
  await t.type(text, o)
}

const MAIL = '[data-thread]'
const TASKS = 'input[placeholder^="Add to Market stall"]'
const CALENDAR = 'text=All day'
const LIBRARY = 'text=Harbor Hours'

export default {
  id: 'fast',
  title: 'Get around fast',
  promise: 'Reach any app without the mouse.',
  about: 'Do things by typing what you want, move between apps with two keys, and learn the few letters that mean the same from app to app.',
  app: 'overview',
  symbol: 'send',
  help: ['search-and-shortcuts'],
  // The ? that is a key has an invisible joiner after it, here and where it is
  // said: a bare one ends the caption there, and is taken for the end of a word.
  read: { 'Ctrl+Shift+Space': 'Control, Shift, Space', '@': 'the at sign', '~': 'the tilde', '?\u2060': 'question mark' },
  open: F.OPEN,

  stage: async (t) => {
    await F.ready(t)
    await F.goTo(t, 'library', LIBRARY)
    await F.goTo(t, 'calendar', CALENDAR)
    await F.stall(t)
    await F.goTo(t, 'todo', TASKS)
    await F.goTo(t, 'mail', MAIL)
    await F.openMail(t, 'th-invoice')
    await F.wroteToday(t)
    await F.habits(t)
    // How Jatayu comes up on the desktop: this window, with its bar ready.
    await t.page.keyboard.press('Control+k')
    await t.settle(500)
    shot = `data:image/jpeg;base64,${(await t.page.screenshot({ type: 'jpeg', quality: 95 })).toString('base64')}`
    await t.page.keyboard.press('Escape')
    await t.settle(300)
    d = await openDesk()
    await t.use('desk', d.surface)
    await F.letter(d)
  },

  beats: [
    {
      id: 'reach',
      chapter: 'Start from anywhere',
      say: 'Thoughts turn up while you’re doing something else. In any program, press Ctrl+Shift+Space. Jatayu comes up, ready for you to type.',
      film: async (t) => {
        await t.show()
        await t.press('Control+Shift+Space', { keys: ['Ctrl', 'Shift', 'Space'], on: 'Ctrl+Shift+Space', do: () => F.raise(d, shot, UP), settle: 300 })
        await t.look(part(UP.x + 63, UP.y, 658), { on: 'comes', ...whole })
      },
    },
    {
      id: 'find',
      chapter: 'Type what you want',
      say: 'Inside Jatayu, it’s Ctrl+K. Type what you want, and it finds the place. Quiet hours gets you that page of Settings. Dark gets you the themes.',
      film: async (t) => {
        await t.use('app')
        await t.show({ on: 0 })
        await bar(t, 'Ctrl+K')
        await t.look(BAR, { on: 'Type', ...whole })
        t.words('On a Mac: ⌘K', { on: 'want', for: 1.8 })
        await t.type('quiet hours', { on: 'Quiet', cps: 20 })
        await t.mark(option(t, /Notifications/), { on: 'page', for: 1.1, pad: 0 })
        await retype(t, 'dark', { on: 'Dark', cps: 14 })
        await t.press('Enter', { on: 'themes', settle: 1200 })
        await cut(t, part(328, 56, 932), 10.3, 18)
      },
      pause: 0.4,
    },
    {
      id: 'log',
      say: 'The bar keeps things, too. Type mood 7/10, and the arrow keys make it a task, a note, or a question for Jatayu. The first row logs it. Press Enter.',
      pause: 0.3,
      film: async (t) => {
        await t.change(async () => {
          await t.page.keyboard.press('Escape')
          await F.habits(t)
        }, { on: 0, fade: 3 })
        await cut(t, LEFT, 0)
        await bar(t, 'too')
        await t.type('mood 7/10', { on: 'mood', cps: 14 })
        // Down the list, and round to its first row again.
        for (const on of ['task', 'note', 'question', 'first']) await t.press('ArrowDown', { keys: ['↓'], on, settle: 150, fade: 2 })
        await t.press('Enter', {
          on: 'Press',
          settle: 1200,
          do: async () => {
            await t.page.keyboard.press('Enter')
            await t.wait(500)
            // The app reads Home again when something in the vault changes.
            await t.eval(async () => (await window.__jl.mod('/src/lib/overview/overview.svelte.ts')).overview.refresh())
          },
        })
        await ring(t, t.page.locator('.habit').first(), { on: 11.15, for: 1.2 })
      },
    },
    {
      id: 'go',
      chapter: 'Go by letter',
      say: 'To change apps, press G, then a letter. M is Mail. C is Calendar. L is Library. Ctrl+K lists them all.',
      film: async (t) => {
        await t.look(null, { on: 0 })
        await go(t, 'm', 'Mail', MAIL, ['G', 'M'])
        // G in the breath before, so that each letter is pressed as it is said.
        await go(t, 'c', 'Calendar', CALENDAR, [4.46, 'C'])
        await go(t, 'l', 'Library', LIBRARY, [6.27, 'L'])
        await bar(t, 'Ctrl+K')
        await cut(t, SHELVES, 'lists', 24)
      },
    },
    {
      id: 'shelf',
      say: 'The bar follows the app you’re in. In Library, type a title, go down one row, and Enter puts it on your shelf.',
      film: async (t) => {
        await ring(t, FIELD, { on: 'bar', for: 1.3, pad: 3 })
        await t.type('Persuasion', { on: 'type', cps: 14 })
        // The bar opens on the row that searches; the one under it adds.
        await t.press('ArrowDown', { keys: ['↓'], on: 'down', settle: 150 })
        await t.press('Enter', { on: 'Enter', settle: 1200 })
        await cut(t, COVERS, 6.3, 16)
        await ring(t, ['Persuasion', 'Jane Austen'].map((s) => t.page.getByText(s, { exact: true }).first()), { on: 'on', for: 1.2, pad: 14 })
      },
    },
    {
      id: 'event',
      say: 'In Calendar, type a plan the way you’d say it. Your AI provider finds the day and time.',
      pause: 0.3,
      film: async (t) => {
        await go(t, 'c', 'Calendar', CALENDAR, [0, 'Calendar'], LEFT)
        await bar(t, 'type')
        await t.type('coffee with marcus thursday 3pm', { on: 'plan', cps: 30 })
        await t.press('Enter', { on: 'Your', settle: 3000 })
        await cut(t, part(468, 205, 812), 'provider', 20)
        await ring(t, t.page.getByText(/^Thursday, December 10/).last(), { on: 'day', for: 0.6, pad: 12 })
        await ring(t, await F.hours(t), { on: 'time', for: 1.6, pad: 5 })
      },
    },
    {
      id: 'keys',
      chapter: 'Keys worth learning first',
      say: 'A few keys mean the same from app to app. In a list, J and K go down and up. E means done, so in Mail it archives. While Undo is showing, Z takes it back.',
      pause: 0.2,
      film: async (t) => {
        await go(t, 'm', 'Mail', MAIL, [0, 'mean'], part(80, 96, 880))
        await t.press('j', { label: 'Down', on: 'J', settle: 700 })
        await t.press('j', { label: 'Down', on: 'down', settle: 700 })
        await t.press('k', { label: 'Up', on: 'up', settle: 700 })
        await t.press('e', { label: 'Archive', on: 'E', settle: 700 })
        await t.look(part(80, 350, 720), { on: 'archives', ...whole })
        await t.mark(t.page.locator('.undo, [role=status]').filter({ hasText: 'Archived' }).first(), { on: 'Undo', for: 0.9 })
        await t.press('z', { label: 'Undo', on: 'Z', settle: 700 })
        // As much of the row as the picture has.
        const back = await t.page.locator(thread('th-short')).boundingBox()
        await t.mark({ x: back.x, y: back.y, w: 788 - back.x, h: back.height }, { on: 'it#2', for: 1.4, pad: 0 })
      },
    },
    {
      id: 'new',
      say: 'In Tasks, E finishes a task, and C starts a new one. Give it a day with @, and minutes with ~.',
      pause: 0.5,
      film: async (t) => {
        await t.change(async () => {
          await F.goTo(t, 'todo', TASKS)
          await t.eval(async () => (await window.__jl.mod('/src/lib/todo/todo.svelte.ts')).todo.open('task-count'))
        }, { on: 0, fade: 3, settle: 900 })
        await cut(t, LIST, 0)
        await t.press('e', { label: 'Done', on: 'E', settle: 600 })
        await t.press('c', { label: 'New', on: 'C', settle: 400 })
        await cut(t, LINE, 'starts', 22)
        await t.type('Buy clips for the stall', { on: 'one', cps: 30 })
        await t.type(' @sat', { on: 'with', cps: 14 })
        await t.type(' ~20m', { on: 7.25, cps: 20 })
        await t.press('Enter', { on: 7.95, settle: 1600 })
        await cut(t, LIST, 8, 14)
        await ring(t, row(t, 'Buy clips for the stall'), { on: 8.4, for: 1.2, pad: 0 })
      },
    },
    {
      id: 'search',
      say: 'In an app with a list, slash searches it. In Mail, type what you remember: from Ana, has an attachment, newer than 30 days. There’s the sign for the stall.',
      pause: 0.1,
      film: async (t) => {
        await t.change(async () => {
          await F.catchUp(t)
          await F.goTo(t, 'mail', MAIL)
          await F.openMail(t, 'th-cover')
        }, { on: 0, fade: 3 })
        await cut(t, LEFT, 0)
        await t.press('/', { keys: ['/'], label: 'Search Mail', on: 'slash' })
        await ring(t, FIELD, { on: 'searches', for: 1.3, pad: 3 })
        await t.type('from:ana', { on: 'from', cps: 22, settle: 2000 })
        await t.type(' has:attachment', { on: 'has', cps: 24, settle: 2000 })
        await t.type(' newer_than:30d', { on: 'newer', cps: 20, settle: 2000 })
        await t.press('Enter', { on: 'There’s' })
        await t.press('j', { label: 'Open it', on: 'sign', settle: 1100 })
        await t.look(part(508, 44, 632), { on: 'stall', dur: 18, ...whole })
      },
    },
    {
      id: 'help',
      chapter: 'Put it together',
      say: 'Forgot a key? Point at its button, or press ?\u2060 for all the keys on this screen. Letters only work when you’re not typing, but Ctrl+K always does.',
      film: async (t) => {
        await t.point(by(t, /^Archive/).last(), { on: 'button', settle: 900 })
        // Out of the way, and far enough back to see all of the sheet.
        t.hide({ on: 'or' })
        await cut(t, part(250, 0, 780), 'press', 14)
        await t.press('?', { keys: ['?'], label: 'Keyboard shortcuts', on: '?', settle: 700 })
        await t.look(part(250, 312, 780), { on: 'screen', ...whole })
        const foot = t.page.getByText(/^Single letters work/)
        await ring(t, foot, { on: 'only', for: 2.2, pad: 14 })
        await ring(t, foot.locator('kbd').first(), { on: 'Ctrl+K', for: 1.6 })
      },
    },
    {
      id: 'run',
      say: 'Now, all of it together.',
      pause: 0.6,
      film: async (t) => {
        await t.change(async () => {
          await t.page.keyboard.press('?')
          await F.endSearch(t, 'th-sign')
          await t.page.mouse.move(700, 660)
        }, { on: 0, settle: 500, fade: 3 })
        await cut(t, LEFTER, 0, 10)
        await t.press('e', { label: 'Archive', on: 'all', settle: 600 })
        await go(t, 'c', 'Calendar', CALENDAR, [], RIGHTER)
        await bar(t)
        await t.type('lunch with ana friday 1pm', { cps: 36 })
        await t.press('Enter', { settle: 1300 })
        await t.look(AFTERNOON, { dur: 14, ...whole })
        t.hold(0.5)
        await go(t, 't', 'Tasks', TASKS, [], LEFTER)
        await t.press('c', { label: 'New', settle: 400 })
        await t.type('Print the stall sign @fri ~30m', { cps: 36 })
        await t.press('Enter', { settle: 1600 })
        await ring(t, row(t, 'Print the stall sign'), { for: 1, pad: 0 })
        t.hold(0.5)
      },
    },
    {
      id: 'recap',
      say: 'So press Ctrl+K and type what you want. G gets you around. Question mark covers the rest.',
      recap: [
        { text: 'Press Ctrl+K and type what you want', on: 'type' },
        { text: 'Press G, then a letter, to change apps', on: 'G' },
        { text: 'Press ? for the keys on this screen', on: 'Question' },
      ],
    },
  ],
}
