// In your browser: an article saved on Monday morning asks the right question
// of a page about a class, and Jatayu fills in the form.

import { ARTICLE, CLASS, goTo, openBrowser, openBrowserSettings, openClip, openLimitSettings, world } from '../capture/scenes/lesson-browser.mjs'

/** The browser, and what stands in for the app behind its side panel. */
let b
// Places in the browser, which is 1088 by 680.
/** The side panel down to where one writes in it, and the page's own words. */
const BESIDE = { x: 205, y: 128, w: 883, h: 552 }
/** What is said in the panel, or the card that is up in it, with the page's
 *  words or its form beside it: nothing at the edges is cut. */
const READ = { x: 344, y: 130, w: 744, h: 465 }
/** The same, a little wider. */
const FORM = { x: 328, y: 120, w: 760, h: 475 }
/** Only the card that asks for one press. */
const ASKS = { x: 715, y: 368, w: 366, h: 228.75 }
/** The extension's button, and the menu that opens under it. */
const MENU = { x: 448, y: 0, w: 640, h: 400 }
// Places in the app, which is 1280 by 800.
/** A shelf of the Library, and the list it is in. */
const SHELF = { x: 0, y: 46, w: 898, h: 561 }
/** An open note. */
const NOTE = { x: 372, y: 98, w: 860, h: 538 }
/** The list of Settings, and the top of the page it opens. */
const LIST = { x: 84, y: 42, w: 730, h: 456 }
/** One card of a page in Settings, its switches and all. */
const ROWS = { x: 362, y: 209, w: 884, h: 552 }

const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o }).first()
/** Round what several lines say, not the width they have to say it in. */
const words = (lines) => lines.evaluateAll((all) => {
  const rects = all.map((el) => {
    const range = document.createRange()
    range.selectNodeContents(el)
    return range.getBoundingClientRect()
  })
  const [x, y] = [Math.min(...rects.map((r) => r.left)) - 18, Math.min(...rects.map((r) => r.top))]
  return { x, y, w: Math.max(...rects.map((r) => r.right)) - x + 10, h: Math.max(...rects.map((r) => r.bottom)) - y }
})
/** The camera is there at once, for a screen that is new all over. */
const fresh = async (t, target, o = {}) => {
  await t.show({ on: o.on ?? 0 })
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: 1, max: 2, on: 0, dur: 2, ...o })
}
/** Write to Jatayu in the panel, and send it. */
const ask = async (t, text, o = {}) => {
  await t.type(text, { target: b.side.locator('#prompt'), on: o.on, cps: o.cps ?? 24 })
  await t.click(b.side.locator('#send'), { settle: 300, then: () => b.asked() })
}
/** What Jatayu answers, as it comes. */
const answer = async (t, text, o = {}) => {
  let sent = 0
  await t.stream(text, async (all) => {
    await b.emit({ type: 'delta', text: all.slice(sent) })
    sent = all.length
  }, { on: o.on, words: 2, fps: o.fps ?? 14 })
  await b.over()
  await t.show({ fade: 3 })
}

export default {
  id: 'browser',
  title: 'In your browser',
  promise: 'Save it. Ask it. Skip the form.',
  about: 'Save an article with three keys, ask a page where the catch is, and let Jatayu fill in the form while you watch.',
  app: 'library',
  symbol: 'globe',
  help: ['connections', 'screen-time'],
  open: { section: 'library', ...world() },

  stage: async (t) => {
    await t.page.getByRole('button', { name: /Articles/ }).first().click()
    await t.page.mouse.move(300, 24)
    await t.wait(700)
    b = await openBrowser()
    await t.use('browser', b.surface)
    await b.go(ARTICLE)
  },

  beats: [
    {
      id: 'save',
      chapter: 'Save it for later',
      say: 'You find a good article, and no time to read it. Press Alt, Shift and L. The link goes on your Articles shelf, in the Library.',
      film: async (t) => {
        await t.show()
        await t.press('l', { keys: ['Alt', 'Shift', 'L'], label: 'Save to Library', on: 'Shift', do: () => b.badge('✓') })
        await t.mark(b.ext, { on: 'L', for: 0.9 })
        await t.use('app')
        await fresh(t, null, { on: 'goes' })
        await t.look(SHELF, { on: 'your', pad: 1, max: 1.7 })
        await t.mark(t.page.locator('[data-row="art-0"]'), { on: 'shelf', for: 1.8 })
      },
    },
    {
      id: 'note',
      say: 'But links break. Press Alt, Shift and N to keep the article itself as a note, without the ads and the pop-ups.',
      film: async (t) => {
        await t.use('browser')
        await b.badge('')
        await fresh(t, null)
        t.words('On a Mac, Alt is the Option key', { on: 'links', for: 2.1 })
        await t.press('n', { keys: ['Alt', 'Shift', 'N'], label: 'Save as note', on: 'Shift', do: () => b.badge('✓') })
        await t.use('app')
        await openClip(t, 'page')
        await fresh(t, null, { on: 'keep' })
        await t.look(NOTE, { on: 'itself', pad: 1, max: 1.7 })
      },
    },
    {
      id: 'part',
      say: 'Only want one paragraph? Select it first, then press the same keys. The note keeps that much, and a link back to the page.',
      film: async (t) => {
        await t.use('browser')
        await b.badge('')
        await b.page.mouse.move(640, 60)
        await b.site.locator('.pop').evaluate((el) => el.remove())
        const para = b.site.locator('#ask')
        await para.evaluate((el) => window.scrollBy(0, el.getBoundingClientRect().top - 132))
        await t.settle(200)
        await fresh(t, { x: 10, y: 80, w: 760, h: 475 })
        await t.drag(para, para, { fromAt: { x: 0.001, y: 0.12 }, toAt: { x: 0.76, y: 0.88 }, on: 'paragraph', frames: 24 })
        await t.press('n', { keys: ['Alt', 'Shift', 'N'], label: 'Save as note', on: 'same', do: () => b.badge('✓') })
        t.hide()
        await t.use('app')
        await openClip(t, 'part')
        await fresh(t, NOTE, { on: 'note' })
        await t.mark(t.page.locator('.ed-content a').first(), { on: 'link', for: 1.8 })
      },
    },
    {
      id: 'connect',
      chapter: 'Connect your browser',
      say: 'These keys come with the browser extension. In Settings, open Connections, then Browser. Press Get the extension, and follow the steps. Turn on Ask Jatayu about pages, press Connect a browser, and copy the code. Click Jatayu in the toolbar, then Options, and paste it there.',
      pause: 1.6,
      film: async (t) => {
        await openBrowserSettings(t)
        await fresh(t, null)
        await t.look(LIST, { on: 'extension', pad: 1, max: 1.8 })
        await t.mark(t.page.locator('.side-nav button, .side-nav a').filter({ hasText: /^\s*Connections\s*$/ }).last(), { on: 'Connections', for: 1.2 })
        await t.mark(t.page.getByRole('radio', { name: 'Browser', exact: true }).or(t.page.getByRole('tab', { name: 'Browser', exact: true })).first(), { on: 'Browser#2', for: 0.9 })
        await t.look({ ...ROWS, y: 180 }, { on: 'Browser>#2', pad: 1, max: 1.7, dur: 20 })
        await t.click(by(t, 'Get the extension'), { on: 'Get', at: { x: 0.9, y: 0.72 }, settle: 500 })
        t.hide()
        await t.reveal(by(t, 'Connect a browser'), { to: 'center', frames: 20 })
        // The steps, close enough to read; then the switches they come before.
        const steps = t.page.getByRole('list', { name: 'Add the extension to your browser' })
        const { y } = await steps.boundingBox()
        await t.look({ x: 366, y: y - 90, w: 650, h: 406 }, { on: 'follow', pad: 1, max: 2, dur: 18 })
        t.words('These steps are for Chrome, Edge and Brave', { on: 'extension>#2', for: 2.3 })
        await t.mark(await words(steps.locator('li')), { on: 'steps', for: 1 })
        await t.look(ROWS, { on: 'Turn', pad: 1, max: 1.7, dur: 18 })
        await t.click(t.page.getByRole('switch', { name: /Ask Jatayu about pages/ }), { on: 'Ask', settle: 400 })
        t.words('Anyone using that browser can ask', { on: 'Jatayu>', for: 1.7 })
        await t.click(by(t, 'Connect a browser'), { on: 'Connect', at: { x: 0.9, y: 0.72 }, settle: 500 })
        const code = await t.eval(() => {
          navigator.clipboard.writeText = async () => {}
          return document.querySelector('input.code-text').value
        })
        await t.click(by(t, 'Copy'), { on: 'copy', at: { x: 0.8, y: 0.75 }, settle: 200 })
        t.hide()
        // Its button, before it is connected: a small menu, and the way to its options.
        await t.use('browser')
        await b.badge('')
        await b.can(null)
        await b.site.locator('body').evaluate(() => {
          getSelection().removeAllRanges()
          window.scrollTo(0, 0)
        })
        await t.settle(200)
        await fresh(t, null, { on: 'code>' })
        await t.look(MENU, { on: 'Click', pad: 1, max: 1.8, dur: 18 })
        // Where Chrome, Edge and Brave put a new extension until it is pinned.
        t.words('Not there? Look under the puzzle piece', { on: 'Jatayu#2', for: 2 })
        await t.click(b.ext, { on: 'toolbar', at: { x: 0.7, y: 0.7 }, settle: 200, then: () => b.menu(true) })
        await t.click(b.pop.locator('#options'), { on: 'Options', at: { x: 0.85, y: 0.8 }, settle: 200, then: async () => {
          await b.menu(false)
          await b.options()
          await b.site.locator('#code').focus()
        } })
        t.hide()
        await t.look({ x: 224, y: 240, w: 640, h: 400 }, { on: 'Options>', pad: 1, max: 2, dur: 18 })
        await b.site.locator('#code').fill(code)
        await t.show({ on: 'paste>', fade: 3 })
        await t.click(b.site.locator('#connect'), { at: { x: 0.7, y: 0.7 }, on: 'end', settle: 500 })
        t.hide()
        await t.frames(18, (i, n) => b.slide('#abilities', 178, 1 - Math.pow(1 - (i + 1) / n, 3)))
      },
    },
    {
      id: 'ask',
      chapter: 'Ask the page',
      say: 'Some pages hide things. Press Alt, Shift and J, and Jatayu opens beside the page. Ask what this costs for two, and it finds the fee in the small print.',
      pause: 0.8,
      film: async (t) => {
        await t.use('browser')
        await b.can(['heartbeats', 'clip', 'ask', 'act'])
        await b.go(CLASS)
        await b.page.mouse.move(640, 60)
        await fresh(t, null)
        await t.press('j', { keys: ['Alt', 'Shift', 'J'], label: 'Ask Jatayu', on: 'Shift', do: () => b.panel(true) })
        t.words('Or click Jatayu in the toolbar', { on: 'opens', for: 1.4 })
        await t.mark(b.ext, { on: 'opens', for: 1.2 })
        await t.look(BESIDE, { on: 'page>', pad: 1, max: 1.8, dur: 20 })
        await ask(t, 'What does this cost for two?', { on: 'Ask', cps: 38 })
        await t.look(READ, { on: 'finds', pad: 1, max: 1.8, dur: 22 })
        await answer(t, '**€80 for two.** That’s €34 each, plus €6 a tile to fire them. The firing is only in the small print.', { on: 'finds', fps: 28 })
        await t.mark(b.site.locator('#small'), { on: 'print', for: 2 })
      },
    },
    {
      id: 'catch',
      say: 'It can read your notes and mail, too. Ask if there’s a catch, and it checks the page against the paragraph you saved. Nothing on the page goes to your AI provider until you press Send.',
      film: async (t) => {
        await t.look(BESIDE, { on: 'read', pad: 1, max: 1.8, dur: 20 })
        await ask(t, 'Is there a catch? Check my notes', { on: 'too', cps: 32 })
        await b.emit({ type: 'toolStarted', name: 'search_notes' })
        await t.settle(200)
        await t.show()
        t.hide()
        await t.look(READ, { on: 'against', pad: 1, max: 1.8, dur: 20 })
        await answer(t, '**The kiln.** Your note says to ask when it runs. Here that’s January 4, so tiles painted in December can’t be collected until January 8.')
        await t.look(BESIDE, { on: 'Nothing', pad: 1, max: 1.8, dur: 22 })
        await t.mark(b.side.locator('#chip'), { on: 'page#2', for: 1.6 })
        await t.mark(b.side.locator('#send'), { on: 'press', for: 1.4 })
      },
    },
    {
      id: 'act',
      chapter: 'Leave the form to Jatayu',
      say: 'Want to go? With Act on, Jatayu can click and type for you. Say what you want, and it finds the form while you watch.',
      film: async (t) => {
        await t.mark(b.side.locator('#act-label'), { on: 'Act', for: 2.2 })
        await ask(t, 'Book two places on Ana’s birthday', { on: 'you>', cps: 32 })
        await b.call('tab_click', { element: await b.ref('Choose a day') }).then(b.done)
        await t.settle(300)
        t.hide()
        await t.show({ on: 'form' })
      },
    },
    {
      id: 'card',
      say: 'Ana’s birthday is in your calendar, so it knows the day. Anything you didn’t write yourself, it shows you first. Check it, then press Fill it in.',
      film: async (t) => {
        await t.look(READ, { on: 0, pad: 1, max: 1.8, dur: 22 })
        const found = 'Your calendar has it on Sunday, December 20.'
        let sent = 0
        await t.stream(found, async (all) => {
          await b.emit({ type: 'delta', text: all.slice(sent) })
          sent = all.length
        }, { on: 'birthday', words: 2, fps: 12 })
        const id = await b.call('tab_fill', { fields: [
          { element: await b.ref('Day'), choice: 'Sunday, December 20' },
          { element: await b.ref('Places'), choice: '2' },
          { element: await b.ref('Your name'), text: 'Sam Weatherby' },
          { element: await b.ref('Email'), text: 'sam@weatherby.example.com' },
        ] })
        await b.page.waitForTimeout(700)
        await b.page.mouse.move(640, 60)
        await t.show({ on: 'so' })
        const card = b.side.locator('.card.ask')
        await t.mark(card.getByText('Sunday, December 20'), { on: 'day', for: 1.3, pad: 3 })
        await t.mark(card.getByText(/^Jatayu wrote this/), { on: 'write', for: 2 })
        await t.mark([card.getByText('Day', { exact: true }), card.getByText('Sunday, December 20'), card.getByText('sam@weatherby.example.com')], { on: 'Check', for: 1.2, pad: 10 })
        await t.click(b.side.locator('.card-yes'), { on: 'Fill', at: { x: 0.8, y: 0.75 }, settle: 200, then: () => b.done(id) })
        t.hide()
      },
    },
    {
      id: 'stops',
      say: 'Before it sends, buys or books anything, it stops and asks. Every time. It never types a password or a card number.',
      film: async (t) => {
        await t.look(FORM, { on: 0, pad: 1, max: 1.8, dur: 14 })
        const id = await b.call('tab_click', { element: await b.ref('Book these places') })
        await b.page.waitForTimeout(700)
        await t.show({ on: 'sends' })
        await t.look(ASKS, { on: 'stops', pad: 1, max: 3, dur: 22 })
        await t.click(b.side.locator('.card-yes'), { on: 'time', at: { x: 0.8, y: 0.75 }, settle: 400, then: () => b.done(id) })
        t.hide()
        await t.look(null, { dur: 20 })
        await answer(t, 'Booked for two on Sunday, December 20, at 10:30. You pay €80 on the day.')
      },
    },
    {
      id: 'time',
      chapter: 'Watch the clock',
      say: 'The same extension counts your time on each website, and can hold you to fifteen minutes at a time. Set that limit in Settings, under Screen time.',
      pause: 1.1,
      film: async (t) => {
        await t.use('app')
        await goTo(t, 'screentime')
        await t.wait(800)
        await t.page.getByText('Apps & sites', { exact: true }).first().click()
        await t.wait(600)
        await t.page.locator('button, [role=radio], [role=tab]').filter({ hasText: /^\s*Sites\s*\d+\s*$/ }).first().click()
        await t.page.mouse.move(300, 24)
        await t.wait(600)
        await fresh(t, null)
        await t.look({ x: 326, y: 46, w: 954, h: 596 }, { on: 'counts', pad: 1, max: 1.8 })
        await t.mark([t.page.getByText(/^\d+ h \d+ min$/).first(), t.page.getByText('3 min', { exact: true }).first()], { on: 'each', for: 1.2, pad: 12 })
        await t.use('browser')
        await b.panel(false)
        await b.closed('channel.example')
        await fresh(t, { x: 222, y: 172, w: 640, h: 400 }, { on: 'hold' })
        await t.mark(await b.around('#blocked', /^You can use it for/), { on: 'fifteen', for: 1.4 })
        await t.use('app')
        await openLimitSettings(t)
        await fresh(t, null, { on: 'Set' })
        await t.look(LIST, { on: 'limit', pad: 1, max: 1.8, dur: 22 })
        await t.mark(t.page.locator('.side-nav button, .side-nav a').filter({ hasText: /^\s*Screen time\s*$/ }).last(), { on: 'Screen', for: 0.8 })
        await t.mark(by(t, 'Add a limit'), { on: 'end', for: 1.4 })
      },
    },
    {
      id: 'recap',
      say: 'So save what you can’t read yet. Ask a page for the catch. And when there’s a form, let Jatayu fill it in.',
      recap: [
        { text: 'Save an article: Alt+Shift+L', on: 'save' },
        { text: 'Ask a page if there’s a catch', on: 'Ask' },
        { text: 'Let Jatayu fill in one form', on: 'let' },
      ],
    },
  ],
}
