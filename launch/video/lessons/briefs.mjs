// Briefs: what matters today, before opening anything, and made to say what
// you want to hear.

import { openDesk } from '../capture/desk.mjs'
import { ASKED, EVENING_AT, MORNING, NOTES, TUESDAY, callCard, ring, withTray } from '../capture/scenes/lesson-briefs.mjs'

const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
const HOME = '.overview > .scroll'
const part = (t, title) => t.page.locator('section.part', { has: t.page.getByRole('heading', { name: title, exact: true }) })
/** Where the camera rests is measured, so that no word, card or column is cut
 *  by the edge of the picture. This is the brief's own column, under Home's
 *  title. */
const COLUMN = { x: 330, y: 105, w: 800, h: 500 }
/** Its top, with the tabs and the arrows and not the buttons after them. */
const TOP = { x: 97, y: 109, w: 770, h: 481 }
const EXPORT = '[data-proposal="prop-export"]'
/** A page of Settings, edge to edge, from `y` down. */
const page = (y) => ({ x: 354, y, w: 901, h: 563 })
/** Its foot, with Save. */
const FOOT = { x: 364, y: 250, w: 880, h: 550 }
const AS_IS = { pad: 1, max: 2.2 }

const section = (t, name) => t.page.locator('li.section', { has: t.page.getByText(name, { exact: true }) })

/** Scroll until a target's top is at `top`, for where neither end nor middle
 *  leaves the rows whole in the picture. */
const slide = async (t, target, top, o) => {
  const { from, by } = await target.evaluate((el, top) => {
    let box = el.parentElement
    while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    window.__briefsBox = box
    return { from: box.scrollTop, by: el.getBoundingClientRect().top - top }
  }, top)
  await t.frames(o.frames, (i, n) => {
    const k = (i + 1) / n
    const y = from + by * (k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2)
    return t.eval((y) => { window.__briefsBox.scrollTop = y }, y)
  }, { on: o.on })
}

/** Home with its brief open, as Read leaves it, and the brief at the top. */
const openBrief = async (t) => {
  await t.eval(async () => {
    ;(await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.()
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    if (app.section !== 'overview') await app.setSection('overview')
    ;(await window.__jl.mod('/src/lib/overview/overview.svelte.ts')).overview.briefOpen = true
  })
  await t.page.getByRole('button', { name: 'Brief settings' }).waitFor()
  await t.settle(500)
  // The card's own title is wholly under Home's, not cut by it.
  await t.eval((sel) => {
    const s = document.querySelector(sel)
    const card = [...s.querySelectorAll('button')].find((b) => b.getAttribute('aria-label') === 'Brief settings')
    s.scrollTop += card.getBoundingClientRect().top - 128
  }, HOME)
  await t.settle(300)
}

export default {
  id: 'briefs',
  title: 'Briefs',
  promise: 'Know what matters before you open anything.',
  about: 'Start the day with one page that says what matters, shape it in your own words, and let Jatayu call you and read it out.',
  app: 'overview',
  symbol: 'sun',
  help: ['briefs', 'home'],
  open: MORNING,

  beats: [
    {
      id: 'read',
      chapter: 'Know your day in a minute',
      say: 'What matters today? Each morning, Jatayu reads your calendar, tasks and mail, and writes one page. The top line says what matters most. Press Read for who you’re meeting, what’s due, and who’s waiting on you.',
      film: async (t) => {
        await t.show()
        await t.look({ x: 94, y: 265, w: 845, h: 528 }, { ...AS_IS, on: 'writes' })
        await t.mark({ x: 112, y: 516, w: 712, h: 42 }, { on: 'top', for: 2.2 })
        await t.click(by(t, 'Read'), { on: 'Read', settle: 900, away: { x: 1180, y: 300 } })
        await t.look(COLUMN, { ...AS_IS, on: 'Read>', dur: 20 })
        await t.reveal(part(t, 'Who you’re meeting'), { on: 'who', to: 'start', frames: 24 })
        await t.reveal(part(t, 'Due today'), { on: 'due', to: 'start', frames: 20 })
        const owed = await part(t, 'Waiting on you').getByRole('heading').boundingBox()
        await t.mark({ x: 341, y: owed.y - 4, w: 694, h: 168 }, { on: 'who’s' })
      },
    },
    {
      id: 'listen',
      say: 'Or press Listen, and hear it while you get dressed. Press the microphone to ask about it, and it waits.',
      film: async (t) => {
        await openBrief(t)
        await t.look(null, { on: 0, dur: 16 })
        await t.click(by(t, 'Listen').first(), { on: 'Listen', settle: 900, away: { x: 700, y: 40 } })
        t.hide({ on: 'hear' })
        await t.look({ x: 340, y: 0, w: 940, h: 587 }, { ...AS_IS, on: 'hear' })
        await t.mark(by(t, 'Ask about this'), { on: 'microphone', for: 2.2, pad: 3 })
      },
    },
    {
      id: 'suggest',
      pause: 1.3,
      chapter: 'It suggests, you decide',
      say: 'The brief changes nothing. Suggestions wait above it, under Needs you. This task has no time set aside, and Wednesday at four is free. Press the check, and it’s on your calendar.',
      film: async (t) => {
        await t.eval(async (sel) => {
          ;(await window.__jl.mod('/src/lib/player/listen.svelte.ts')).listening.stop()
          ;(await window.__jl.mod('/src/lib/overview/overview.svelte.ts')).overview.briefOpen = false
          document.querySelector(sel).scrollTop = 0
        }, HOME)
        await t.page.mouse.move(700, 60)
        await t.settle(700)
        t.hide({ on: 0 })
        await t.look(null, { on: 0, dur: 14 })
        await t.look({ x: 88, y: 106, w: 602, h: 376 }, { ...AS_IS, on: 'Suggestions' })
        await t.mark(t.page.getByText('Needs you', { exact: true }).first(), { on: 'Needs', for: 1.2, pad: 5 })
        await t.mark(EXPORT, { on: 'task', for: 3 })
        await t.click(t.page.locator(EXPORT).getByRole('button', { name: 'Accept suggestion' }), { on: 'check', settle: 700, away: { x: 700, y: 40 } })
        t.hide({ on: 'it’s' })
        // Straight to where it went: one move of the camera, not two.
        await t.eval(async () => (await window.__jl.mod('/src/lib/state.svelte.ts')).app.setSection('calendar'))
        await t.settle(1800)
        await t.show({ on: 'it’s' })
        await t.look({ x: 328, y: 98, w: 952, h: 595 }, { ...AS_IS, on: 'it’s', dur: 20 })
        await t.mark({ x: 767, y: 623, w: 128, h: 36 }, { on: 'calendar', for: 1.8, pad: 4 })
      },
    },
    {
      id: 'order',
      chapter: 'Make it yours',
      say: 'To change it, open the brief and press Settings. Each brief has a tab, and a switch to turn it on. Move up what you look for first, uncheck what you never read, and pick a length.',
      film: async (t) => {
        // From Home as it is found, with the brief closed: Settings is only on
        // an open one.
        await t.eval(async (sel) => {
          const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
          await app.setSection('overview')
          ;(await window.__jl.mod('/src/lib/overview/overview.svelte.ts')).overview.briefOpen = false
          await new Promise((r) => setTimeout(r, 400))
          document.querySelector(sel).scrollTop = 0
        }, HOME)
        await t.settle(900)
        await t.look(null, { on: 0, dur: 10 })
        await t.click(by(t, 'Read'), { on: 'open', settle: 300, then: () => openBrief(t) })
        await t.click(by(t, 'Brief settings'), { on: 'Settings', settle: 700, away: { x: 700, y: 40 }, then: () => t.page.getByText('What to include', { exact: true }).waitFor() })
        t.hide({ on: 'Each' })
        await t.look(page(48), { ...AS_IS, on: 'Each', dur: 18 })
        await t.mark(t.page.getByRole('tablist', { name: 'Briefs' }), { on: 'tab', for: 0.7 })
        await t.mark(t.page.getByRole('switch', { name: /^Morning brief/ }), { on: 'switch', for: 1 })
        await t.look(page(162), { ...AS_IS, on: 'on', dur: 24 })
        await slide(t, section(t, 'Waiting on you'), 664, { on: 'on', frames: 22 })
        const up = by(t, 'Move Due today up')
        await t.click(up, { on: 'look', settle: 250 })
        await t.click(up, { settle: 250, away: { x: 700, y: 40 } })
        await t.look(page(48), { ...AS_IS, on: 'uncheck', dur: 16 })
        await slide(t, section(t, 'Goals'), 48, { on: 'uncheck', frames: 12 })
        await t.click(section(t, 'Something to know').getByRole('checkbox'), { on: 'never', settle: 250, away: { x: 700, y: 40 } })
        t.hide({ on: 'read>' })
        await t.mark(t.page.getByRole('radiogroup', { name: 'Length' }), { on: 'pick', for: 1.3 })
      },
    },
    {
      id: 'else',
      say: 'The best part is Anything else to include. Ask in your own words. This one looks in your journal, a year back. What it reads goes to your AI provider, unless your model runs on your computer.',
      film: async (t) => {
        const box = t.page.getByPlaceholder(/^End with one line/)
        t.hide({ on: 0 })
        await t.look(page(186), { ...AS_IS, on: 0, dur: 24 })
        await t.reveal(box, { on: 0, to: 'center', frames: 24 })
        await t.mark(t.page.getByText('Anything else to include', { exact: true }), { on: 'Anything', for: 1.6, pad: 5 })
        await t.type(ASKED, { target: box, on: 'Ask', cps: 27 })
        const b = await box.boundingBox()
        await t.mark({ x: b.x + 4, y: b.y + 5, w: 386, h: 28 }, { on: 'journal', for: 2, pad: 2 })
        // Where a model is chosen, while the words are about it.
        await t.look(null, { on: 'provider', dur: 18 })
        const m = await t.page.locator('nav, aside').getByText('Models', { exact: true }).first().boundingBox()
        await t.mark({ x: m.x - 28, y: m.y, w: 200, h: m.height }, { on: 'model', for: 1.6, pad: 9 })
      },
    },
    {
      id: 'made',
      pause: 1.7,
      say: 'Press Save, then Make one now, at the top. A minute or two later, it’s on Home, and it ends with your journal, a year ago today.',
      film: async (t) => {
        await t.look(FOOT, { ...AS_IS, on: 0, dur: 14 })
        await t.click(by(t, 'Save').last(), { on: 'Save', settle: 700 })
        await t.look(page(48), { ...AS_IS, on: 'then', dur: 18 })
        await t.reveal(t.page.getByRole('tablist', { name: 'Briefs' }), { on: 'then', to: 'end', frames: 18 })
        await t.click(by(t, 'Make one now').first(), { on: 'top', settle: 600, away: { x: 700, y: 40 } })
        await t.later(75)
        await t.eval(() => window.__jlBriefReady())
        await openBrief(t)
        await t.page.getByRole('heading', { name: 'A year ago today' }).waitFor({ timeout: 15000 })
        await t.settle(700)
        t.hide({ on: 'later' })
        await t.show({ on: 'it’s' })
        await t.look({ ...COLUMN, y: 162 }, { ...AS_IS, on: 'it’s', dur: 18 })
        await t.reveal(part(t, 'A year ago today'), { on: 'and', to: 'center', frames: 26 })
        // The part runs the width of the card, and its words do not.
        const head = await part(t, 'A year ago today').getByRole('heading').boundingBox()
        await t.look({ x: 330, y: head.y - 226, w: 685, h: 428 }, { ...AS_IS, on: 'journal', dur: 20 })
        await t.mark({ x: 341, y: head.y - 4, w: 644, h: 104 }, { on: 'year', for: 3.2 })
      },
    },
    {
      id: 'meeting',
      chapter: 'All through the day',
      say: 'If Jatayu takes your meeting notes, a smaller brief comes up a minute before you meet: who’s coming, what you meant to raise, and what’s open between you.',
      film: async (t) => {
        const d = await openDesk({ now: '2026-12-07T15:59:00Z' })
        await d.win('five', { title: 'Chapter five', x: 466, y: 60, w: 392, h: 660, html: NOTES })
        await t.use('desk', d.surface)
        await t.show({ on: 0 })
        const panel = await d.panel([callCard()])
        await t.settle(500)
        await t.show({ on: 'comes' })
        await t.look({ x: 880, y: 40, w: 400, h: 506 }, { on: 'minute', pad: 1.02, max: 1.7 })
        const at = async (a, b) => {
          const y = (n) => panel.getByText(n, { exact: true }).first().boundingBox()
          const [one, two] = [await y(a), await y(b)]
          return { x: 927, y: one.y - 4, w: 322, h: two.y - one.y - 5 }
        }
        await t.mark(await at('Who’s coming', 'Confirm the dates for chapter five.'), { on: 'who’s', for: 1.3, pad: 4 })
        await t.mark(await at('To raise', 'Worth covering'), { on: 'meant', for: 1.5, pad: 4 })
        await t.mark(await at('Worth covering', 'Start recording'), { on: 'open', for: 1.6, pad: 4 })
      },
    },
    {
      id: 'evening',
      say: 'The evening brief says what got done, and what tomorrow needs. The weekly one comes on Sunday. The arrow opens older ones.',
      film: async (t) => {
        await t.use('evening', EVENING_AT)
        await t.wait(5000)
        await t.show({ on: 0 })
        await t.click(by(t, 'Read'), { on: 'says', settle: 900, then: () => openBrief(t), away: { x: 1200, y: 420 } })
        await t.look({ x: 330, y: 318, w: 744, h: 465 }, { ...AS_IS, on: 'what', dur: 24 })
        const next = await part(t, 'Tomorrow').getByRole('heading').boundingBox()
        await t.mark({ x: 341, y: next.y - 4, w: 330, h: 102 }, { on: 'tomorrow', for: 0.8, pad: 4 })
        await t.look(TOP, { ...AS_IS, on: 'needs>', dur: 18 })
        await t.click(by(t, 'Weekly'), { on: 'weekly', settle: 800, away: { x: 1200, y: 420 } })
        await t.click(by(t, 'Previous brief'), { on: 'arrow', settle: 700 })
      },
    },
    {
      id: 'phone',
      pause: 2,
      chapter: 'Let it come to you',
      say: 'Got Jatayu on your phone? Under Where it goes, turn on Your phone for a notification. Add Call me with it, press Save, and tomorrow Jatayu rings and reads it out.',
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('briefs'))
        await t.settle(2600)
        const where = t.page.getByText('Where it goes', { exact: true })
        await where.evaluate((el) => el.scrollIntoView({ block: 'start' }))
        await t.settle(300)
        t.hide({ on: 0 })
        await t.look(null, { on: 0, dur: 14 })
        await t.look(page(80), { ...AS_IS, on: 'Under' })
        await t.click(t.page.getByRole('switch', { name: /^Your phone/ }), { on: 'Your#2', settle: 400 })
        await t.click(t.page.getByRole('switch', { name: /^Call me with it/ }), { on: 'Call', settle: 400 })
        await t.look(FOOT, { ...AS_IS, on: 'it#2', dur: 14 })
        await t.click(by(t, 'Save').last(), { on: 'Save', settle: 300 })
        await t.use('phone', TUESDAY)
        await t.wait(5000)
        await t.eval(ring)
        await t.settle(600)
        // It rings for two seconds before it is picked up.
        await t.show({ on: 'tomorrow' })
        await t.click(by(t, 'Answer'), { on: 'out>', settle: 1500 })
        t.hide({})
      },
    },
    {
      id: 'running',
      pause: 0.7,
      say: 'Briefs are written while your computer’s awake, with Jatayu running and your vault unlocked. So tonight, close the window, but don’t quit or press Lock.',
      film: async (t) => {
        // The call goes on drawing behind the window otherwise, and every
        // picture of the window waits for it.
        await t.page.goto('about:blank')
        await t.use('evening')
        await t.page.bringToFront()
        await t.eval(withTray)
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('general'))
        await t.settle(1500)
        const row = t.page.getByText(/^Show Jatayu in the/)
        // With a row's edge at the top of both pictures below.
        await row.evaluate((el) => {
          el.scrollIntoView({ block: 'center' })
          let box = el.parentElement
          while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
          const b = el.getBoundingClientRect()
          box.scrollTop += b.top + b.height / 2 - 470
        })
        await t.settle(300)
        t.hide({ on: 0 })
        await t.look(null, { on: 0, dur: 1 })
        await t.look(page(237), { ...AS_IS, on: 'awake' })
        await t.mark([row, t.page.getByText(/^Closing the window keeps/), t.page.getByRole('switch', { name: /^Show Jatayu in the/ })], { on: 'close', for: 1.2, pad: 14 })
        await t.look({ x: 0, y: 250, w: 880, h: 550 }, { ...AS_IS, on: 'don’t', dur: 18 })
        await t.mark(by(t, 'Lock').last(), { on: 'Lock', for: 1.8, pad: 2 })
      },
    },
    {
      id: 'recap',
      say: 'Read your brief before your mail. Add a line of your own. Let it call you.',
      recap: [
        { text: 'Read the brief before your mail', on: 'read' },
        { text: 'Add a line in Anything else to include', on: 'Add' },
        { text: 'Turn on Call me with it', on: 'Let' },
      ],
    },
  ],
}
