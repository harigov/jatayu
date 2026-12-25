// Routines: a weekly job said once, tried before it is trusted, and what it
// does while nobody is looking. One late invoice runs through it.

import { FRIDAY, HANDS, KEEP, MORNING, NEXT_WEEK, NINE, UNPAID, hands, withTray } from '../capture/scenes/lesson-routines.mjs'

const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
const AWAY = { x: 700, y: 20 }
const AS_IS = { pad: 1, max: 2.2 }
const run = (t, name) => t.eval((n) => window.__ro[n](), name)
const mod = (t, path, fn, arg) => t.eval(async ([path, body, arg]) => new Function('m', 'arg', `return (${body})(m, arg)`)(await window.__jl.mod(path), arg), [path, String(fn), arg])
const pane = (t, name) => mod(t, '/src/lib/assistant/assistant.svelte.ts', (m, name) => { m.assistant.pane = name }, name)
/** The card of one routine, and what is on it. */
const card = (t, name) => t.page.locator('article.card', { has: t.page.getByText(name, { exact: true }) }).first()
const box = (t) => t.page.getByPlaceholder(/Ask or tell/).last()
/** One row of a page of Settings: its name, its hint and its switch. */
const row = (t, name, hint) => [t.page.getByText(name, { exact: true }).last(), t.page.getByText(hint).last(), t.page.getByRole('switch', { name: new RegExp('^' + name) })]
/** The words themselves, not the width of the page they stand in: all of
 *  them, or the ones asked for. */
const words = (target, only) => target.first().evaluate((el, only) => {
  const r = document.createRange()
  r.selectNodeContents(el)
  if (only) {
    let from = el.textContent.indexOf(only)
    if (from < 0) throw new Error(`“${only}” is not there`)
    let to = from + only.length
    const nodes = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n; (n = nodes.nextNode()) && to >= 0; from -= n.length, to -= n.length) {
      if (from >= 0 && from < n.length) r.setStart(n, from)
      if (to > 0 && to <= n.length) r.setEnd(n, to)
    }
  }
  const b = r.getBoundingClientRect()
  return { x: b.x, y: b.y, w: b.width, h: b.height }
}, only)
/** The camera is there at once, for a screen that is new all over. */
const cut = async (t, target, on) => t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: 1, max: 2.2, on, dur: 2 })
/** A page of Settings, or the Assistant's routines, with a little air at its
 *  sides, from `y` down. */
const page = (y) => ({ x: 352, y, w: 904, h: 565 })
const CARDS = page(165)
const END = page(235)
/** Scroll the page a target is on until its top is at `y`, or be there at once
 *  when nothing says how. The page gets room under its last thing to do it in,
 *  as a longer list would; `letGo` takes that away again. */
const bring = async (t, target, y, o, tries = 0) => {
  const way = await target.first().evaluate((el, y) => {
    let box = el.parentElement
    while (!/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement
    box.dataset.held = ''
    box.style.paddingBottom = '600px'
    return el.getBoundingClientRect().top - y
  }, y)
  if (o) return t.scroll('[data-held]', way, o)
  await t.page.locator('[data-held]').evaluate((el, way) => (el.scrollTop += way), way)
  // A page that has only now opened goes to its own top once more.
  await t.wait(400)
  if (Math.abs((await target.first().boundingBox()).y - y) < 1.5) return
  if (tries > 8) throw new Error('the page does not stay where it is put')
  await bring(t, target, y, o, tries + 1)
}
const letGo = (t) => t.eval(() => {
  for (const el of document.querySelectorAll('[data-held]')) {
    delete el.dataset.held
    el.style.paddingBottom = ''
  }
})
/** An empty chat, from the examples down to the box to write in. */
const BOX = { x: 424, y: 325, w: 760, h: 475 }
/** A page of the Assistant with its name over it, which stays when the page is
 *  scrolled. */
const NAMED = { x: 336, y: 48, w: 944, h: 590 }
/** The top of the window, close: the search field, and what is right under it. */
const TOP = { x: 334, y: 0, w: 692, h: 432.5 }
/** What is said in the Assistant's own page, from the top. */
const CHAT = { x: 420, y: 160, w: 768, h: 480 }
/** The same page from its foot up, close enough that no line is cut at the top. */
const ASKED = { x: 434, y: 338, w: 739.2, h: 462 }
/** The mail that is open, without the edge of the list beside it. */
const MAIL = (y) => ({ x: 710, y, w: 570, h: 356.25 })

const SAID = 'Every Friday at four, list what I finished this week and what slipped, and put it in a note.'

export default {
  id: 'routines',
  title: 'Routines',
  promise: 'Say it once. It happens every week.',
  about: 'Hand a weekly job to Jatayu in one sentence, try it before you trust it, and know what it does while you’re away.',
  app: 'assistant',
  symbol: 'clock',
  help: ['routines'],
  open: MORNING,

  stage: async (t) => {
    await t.page.emulateMedia({ reducedMotion: 'reduce' })
    await t.eval(hands, HANDS)
    await run(t, 'ready')
    await t.wait(1500)
    await t.page.mouse.move(AWAY.x, AWAY.y)
  },

  beats: [
    {
      id: 'say',
      chapter: 'Say it once',
      say: 'Some jobs come back every week. Hand one over, once. In a chat, say what you want, and when.',
      film: async (t) => {
        await t.show()
        await t.look(BOX, { ...AS_IS, on: 'Hand' })
        await t.expectTurn({ title: 'What I finished, every Friday' })
        await t.type(SAID, { target: box(t), on: 'once', cps: 30, every: 3 })
        // The answer comes at the top, so the camera is there first.
        t.push({ kind: 'cam', rect: await t.rect(CHAT), pad: 1, max: 2.2, dur: 14 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
      },
    },
    {
      id: 'made',
      say: 'Now it’s a routine, with a name and a time. Find it in the Assistant app, under Routines, and press Edit to change it.',
      film: async (t) => {
        await run(t, 'make')
        await t.turn([
          { tool: 'create_routine', args: { name: FRIDAY.name }, summary: `created routine ${FRIDAY.name}`, took: 0.2 },
          'Done. **What I finished** runs every Friday at 16:00 and leaves you a note. The first one is this Friday, December 11.',
        ], { on: 0.2, words: 4, fps: 18 })
        await t.mark(await words(t.page.getByText(/runs every Friday at/).last(), 'What I finished runs every Friday at 16:00'), { on: 'name', for: 1.7, pad: 4 })
        await t.look(null, { on: 'Find', dur: 18 })
        await t.click(t.page.getByRole('button', { name: /^Routines/ }).first(), { on: 'under', settle: 800, away: AWAY })
        await t.look(CARDS, { ...AS_IS, on: 'Routines>', dur: 20 })
        t.hide({ on: 'Routines>' })
        await t.mark(card(t, FRIDAY.name).getByRole('button', { name: 'Edit' }), { on: 'Edit', for: 1.6, pad: 4 })
      },
    },
    {
      id: 'run',
      chapter: 'Try it before Friday',
      say: 'Don’t wait for Friday. Press Run now, and give it a minute. Under History, See steps shows everything it did.',
      film: async (t) => {
        const c = card(t, FRIDAY.name)
        await t.click(c.getByRole('button', { name: 'Run now' }), { on: 'Run', settle: 500 })
        t.hide({ on: 'minute' })
        await t.page.mouse.move(AWAY.x, AWAY.y)
        // From the routine's own words down. A run asked for by hand isn't one
        // of its Fridays, so the line above them goes on saying “not run yet”.
        t.push({ kind: 'cam', rect: await t.rect(NAMED), pad: 1, max: 2.2, on: 'minute', dur: 20 })
        await bring(t, c.locator('.said'), 111, { on: 'minute', frames: 18 })
        await t.later(80)
        await run(t, 'finish')
        await t.settle(500)
        await t.click(c.getByRole('button', { name: 'History' }), { on: 'History', settle: 500 })
        await t.click(c.getByRole('button', { name: 'See steps' }), { on: 'steps', settle: 1200, away: AWAY, fade: 10, then: () => letGo(t) })
        t.hide({ on: 'steps' })
        await cut(t, CHAT, 'steps')
        const [first, last] = [await t.page.getByText('Listed tasks').boundingBox(), await t.page.getByText(/^created note/).boundingBox()]
        await t.mark({ x: 438, y: first.y - 12, w: 732, h: last.y + last.height - first.y + 24 }, { on: 'everything', for: 2, pad: 0 })
      },
    },
    {
      id: 'fix',
      say: 'Not quite right? Say so below. This run has read your mail, so Jatayu shows you the change first. Press Save, and it sticks.',
      // Long enough to read what it says it did.
      pause: 0.8,
      film: async (t) => {
        await t.expectTurn({})
        await t.look(BOX, { ...AS_IS, on: 0, dur: 18 })
        await t.type('Leave out the errands.', { target: box(t), on: 'Say', cps: 24, every: 2 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
        await t.turn([{ tool: 'list_routines', args: {}, summary: '2 results', took: 0 }], { on: 'read', end: false })
        await t.turn([{ ask: KEEP }], { on: 'shows', end: false })
        await t.look(ASKED, { ...AS_IS, on: 'shows', dur: 16 })
        await t.mark(await words(t.page.getByText(/instructions: Look back/).last(), 'Leave out the errands.'), { on: 'change', for: 1.3, pad: 4 })
        await t.click(by(t, 'Save').last(), {
          on: 'Save',
          settle: 400,
          away: AWAY,
          then: async () => {
            await run(t, 'lighter')
            await t.eval(([callId, name, summary]) => window.__jlTurns.now.onEvent({ type: 'toolFinished', callId, name, ok: true, summary }), [`call-${t.calls}`, 'update_routine', `updated routine ${FRIDAY.name}`])
          },
        })
        t.hide({})
        await t.turn([
          { tool: 'update_note', args: {}, summary: 'updated note What I finished, November 30 to December 6', took: 0 },
          'Done. They’re out of this week’s note, and they’ll stay out.',
        ], { words: 4, fps: 18 })
      },
    },
    {
      id: 'note',
      say: 'Here’s the note. One thing slipped, the one nobody likes: asking to be paid.',
      film: async (t) => {
        await mod(t, '/src/lib/state.svelte.ts', (m) => m.app.goTo('notes'))
        await mod(t, '/src/lib/notes/notes.svelte.ts', (m) => m.notes.openNote('n-finished'))
        await t.settle(1500)
        await t.show({ on: 0 })
        await cut(t, { x: 330, y: 48, w: 950, h: 594 }, 0)
        await t.look({ x: 370, y: 160, w: 720, h: 450 }, { ...AS_IS, on: 'One' })
        await t.mark(await words(t.page.getByText(/^Asking Nadia about/)), { on: 'slipped', for: 3.6, pad: 12 })
      },
    },
    {
      id: 'new',
      chapter: 'Hand over the awkward one',
      say: 'So give that its own routine. Press Ctrl+K, type new routine, and pick it. Say what to look for, and what you want back. Then pick a time and a day.',
      film: async (t) => {
        // The search field and its list, close enough to read what is typed.
        await t.look(TOP, { ...AS_IS, on: 'routine>', dur: 20 })
        await t.press('Control+k', { keys: ['Ctrl', 'K'], label: 'On a Mac: ⌘K', on: 'Ctrl+K', settle: 500 })
        await t.type('new routine', { on: 'type', cps: 14, every: 1 })
        await t.click(t.page.getByRole('option', { name: /New routine/ }).first(), { on: 'it', settle: 1200, away: AWAY })
        t.hide({ on: 'it' })
        await cut(t, page(48), 'it')
        await t.type(UNPAID.name, { target: t.page.getByLabel('Name', { exact: true }), on: 'it>', cps: 60, every: 3, settle: 50 })
        await t.type(UNPAID.words, { target: t.page.getByLabel('What it should do'), on: 'Say', cps: 48, every: 4 })
        // The page's end comes up, with when it runs at the top of the picture.
        await t.look(END, { ...AS_IS, on: 'Then', dur: 20 })
        await t.reveal(by(t, 'Save'), { on: 'Then', frames: 20 })
        await t.change(() => t.page.getByLabel('Time', { exact: true }).fill('09:00'), { on: 'time', settle: 200 })
        await t.click(by(t, 'Monday'), { on: 'day', settle: 300 })
      },
    },
    {
      id: 'where',
      say: 'Each result is saved under What Jatayu did. It can come to you too: as a notification, a call, or an email.',
      // Long enough to read the line about a phone.
      pause: 0.4,
      film: async (t) => {
        t.hide({ on: 0 })
        await t.mark(await words(t.page.getByText(/^Every run is saved under/)), { on: 'saved', for: 1.8, pad: 8 })
        await t.click(t.page.getByRole('switch', { name: /^Your phone/ }), { on: 'can', settle: 400, away: AWAY })
        t.hide({ on: 'to' })
        // High enough that the line under the window covers none of it.
        await bring(t, t.page.getByText('When it’s done', { exact: true }), 270, { on: 'to', frames: 18 })
        t.words('No “Your phone” here? Connect one in Settings, under Devices.', { on: 'notification', for: 3.2 })
        await t.mark(row(t, 'Your phone', /^Sends a notification/), { on: 'notification', for: 0.9, pad: 18 })
        await t.mark(row(t, 'Call me with it', /^Your phone rings/), { on: 'call', for: 0.8, pad: 18 })
        await t.mark(row(t, 'Email it to me', /to itself\.$/), { on: 'email', for: 1.2, pad: 18 })
      },
    },
    {
      id: 'careful',
      chapter: 'While you’re away',
      say: 'With nobody watching, it never sends mail without your yes. It leaves a draft. Turn on Ask me when it needs me, and press Save.',
      // Long enough to see it in the list.
      pause: 0.8,
      film: async (t) => {
        await t.mark(row(t, 'Ask me when it needs me', /^Before deleting or sending/), { on: 'sends', for: 2.2, pad: 18 })
        await t.click(t.page.getByRole('switch', { name: /^Ask me when it needs me/ }), { on: 'Ask', settle: 400 })
        // The list, at the new one.
        const made = card(t, UNPAID.name)
        await t.click(by(t, 'Save'), {
          on: 'Save',
          settle: 700,
          away: AWAY,
          then: async () => {
            await made.waitFor()
            await t.settle(600)
            await bring(t, made, 58)
          },
        })
        await cut(t, TOP, 'Save')
        t.hide({})
      },
    },
    {
      id: 'monday',
      say: 'Monday at nine, your phone asks: friendly, or firm? Tap one. A minute later, the reminder’s in your mail. Read it, and press Send.',
      pause: 0.6,
      film: async (t) => {
        await t.use('phone', NINE)
        await t.wait(4000)
        await mod(t, '/src/lib/ui/panels.svelte.ts', (m) => m.panels.openSettings('activity'))
        // On a busy machine the page is late, and Home would be in the picture.
        await by(t, 'Friendly').waitFor({ timeout: 45000 })
        await t.settle(1500)
        await t.show({ on: 0 })
        await t.click(by(t, 'Friendly'), { on: 'Tap', settle: 700 })
        t.hide({ on: 'one>' })
        await t.use('app')
        await t.page.bringToFront()
        await t.later(42 * 60)
        await run(t, 'reminder')
        await letGo(t)
        await mod(t, '/src/lib/ui/panels.svelte.ts', (m) => m.panels.closeSettings())
        await mod(t, '/src/lib/state.svelte.ts', (m) => m.app.goTo('mail'))
        await t.settle(1500)
        await mod(t, '/src/lib/mail/mail.svelte.ts', (m) => m.mail.openThreadById('th-invoice'))
        await t.settle(1500)
        // The bar at the top goes by its own clock, and is a moment behind.
        await t.page.getByText('in 27 min').first().waitFor({ timeout: 45000 }).catch(() => {})
        await t.show({ on: 'minute' })
        await cut(t, null, 'minute')
        await t.look(MAIL(173), { pad: 1, max: 2.3, on: 'later', dur: 24 })
        await t.click(by(t, 'Edit').first(), { on: 'mail', settle: 900, away: AWAY })
        t.hide({ on: 'mail>' })
        await t.look(MAIL(443.75), { pad: 1, max: 2.3, on: 'mail>', dur: 18 })
        await t.mark(by(t, 'Send').last(), { on: 'Send', for: 1.8, pad: 10 })
      },
    },
    {
      id: 'when',
      say: 'Routines need Jatayu running and your vault unlocked. Keep it in the tray, and you can close the window. The Lock button stops them. Ctrl+L only covers the screen.',
      film: async (t) => {
        await t.eval(withTray)
        await mod(t, '/src/lib/ui/panels.svelte.ts', (m) => m.panels.openSettings('general'))
        await t.settle(1500)
        const tray = t.page.getByText(/^Show Jatayu in the/)
        await tray.evaluate((el) => el.scrollIntoView({ block: 'center' }))
        await t.settle(300)
        await t.show({ on: 0 })
        await cut(t, null, 0)
        await t.look(page(189), { ...AS_IS, on: 'running' })
        await t.mark([tray, t.page.getByText(/^Closing the window keeps/), t.page.getByRole('switch', { name: /^Show Jatayu in the/ })], { on: 'Keep', for: 2.4, pad: 18 })
        t.words('It’s in Settings, under General. On a Mac, it’s the menu bar.', { on: 'Keep', for: 2.5 })
        await t.look({ x: 0, y: 252, w: 876.8, h: 548 }, { ...AS_IS, on: 'window', dur: 18 })
        await t.mark(by(t, 'Lock').last(), { on: 'Lock', for: 1.6, pad: 2 })
        await t.press('Control+l', { keys: ['Ctrl', 'L'], label: 'On a Mac: ⌘L', on: 'Ctrl+L', settle: 1200 })
        await cut(t, { x: 240, y: 150, w: 800, h: 500 }, 'Ctrl+L')
      },
    },
    {
      id: 'late',
      say: 'Computer asleep? A run over an hour late is skipped, and you’re told why.',
      film: async (t) => {
        await t.use('later', NEXT_WEEK)
        await t.wait(3500)
        await t.page.emulateMedia({ reducedMotion: 'reduce' })
        await mod(t, '/src/lib/assistant/assistant.svelte.ts', (m) => m.assistant.start())
        await pane(t, 'runs')
        await t.settle(900)
        await t.show({ on: 0 })
        t.words('A week later', { on: 0, for: 2.4 })
        // Where it is: the Assistant, and the first of its tabs.
        await cut(t, { x: 0, y: 54, w: 1024, h: 640 }, 0)
        await t.mark(t.page.getByRole('tab', { name: 'What Jatayu did', exact: true }), { on: 0.3, for: 1.4, pad: 5 })
        const skip = t.page.locator('article.card', { has: t.page.getByText('Skipped', { exact: true }) }).first()
        t.push({ kind: 'cam', rect: await t.rect(NAMED), pad: 1, max: 2.2, on: 'over', dur: 24 })
        await t.reveal(skip, { to: 'center', on: 'over', frames: 24 })
        await t.mark(skip, { on: 'skipped', for: 2.8, pad: -3 })
      },
    },
    {
      id: 'three',
      chapter: 'Three to start with',
      say: 'Three worth having. On Monday, who hasn’t paid you. On weekday mornings, your Feed in five lines. And on Sunday evening, what next week needs.',
      film: async (t) => {
        const cards = ['Unpaid invoices', 'New in my Feed', 'The week ahead'].map((n) => card(t, n))
        // The first at the top of the picture, so all three are in it.
        await cards[0].evaluate((el) => {
          let box = el.parentElement
          while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
          box.scrollTop += el.getBoundingClientRect().top - 247
        })
        await t.settle(300)
        await t.show({ on: 0 })
        await cut(t, { x: 364, y: 238, w: 880, h: 550 }, 0)
        await t.mark(cards[0], { on: 'Monday', for: 1.8, pad: -3 })
        await t.mark(cards[1], { on: 'weekday', for: 2.8, pad: -3 })
        await t.mark(cards[2], { on: 'Sunday', for: 2, pad: -3 })
      },
    },
    {
      id: 'recap',
      say: 'Say one weekly job in a chat. Press Run now, and read the steps. Then keep Jatayu in the tray.',
      recap: [
        { text: 'Say one weekly job in a chat', on: 'say' },
        { text: 'Press Run now, then See steps', on: 'Press' },
        { text: 'Keep Jatayu in the tray', on: 'keep' },
      ],
    },
  ],
}
