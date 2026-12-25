// Working with Jatayu: one market stall, handed over a piece at a time.

import { cards, deskWithNotice, staging } from '../capture/scenes/lesson-assistant.mjs'

const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
// Where the camera stands, in CSS pixels. Over the week, the chat with Friday
// and Saturday beside it, whole: the picture begins on the line between two
// days, and never in the middle of a word.
const week = (y) => ({ x: 684, y, w: 596, h: 372.5 })
const WEEK_TOP = week(50)
const WEEK_LOW = week(427.5)
// From the research on the chat is as wide as `WIDE`, so that it fills the
// picture by itself.
const WIDE = 520
const chat = (y) => ({ x: 762, y, w: 518, h: 323.75 })
const CHAT_TOP = chat(150)
const CHAT_LOW = chat(476)
/** A page of Settings, without the list at its left. */
const PAGE = { x: 362, y: 48, w: 884, h: 552.5 }
const WEB_PAGE = { x: 340, y: 72, w: 928, h: 580 }
const near = { pad: 1, max: 2.6 }
const AWAY = { x: 640, y: 24 }
const button = (t, name) => t.page.getByRole('button', { name, exact: true }).first()
/** The same place, from a little over the top of something. */
const from = async (t, place, target, over) => {
  const y = (await t.rect(target)).y / t.s.dpr - over
  return place(Math.max(48, Math.min(800 - place(0).h, y)))
}
/** Where a few of a line's words stand. */
const words = (t, loc, text) => loc.first().evaluate((el, text) => {
  const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
  for (let n; (n = walk.nextNode()); ) {
    const i = n.data.indexOf(text)
    if (i < 0) continue
    const range = document.createRange()
    range.setStart(n, i)
    range.setEnd(n, i + text.length)
    const r = range.getBoundingClientRect()
    return { x: r.x, y: r.y, w: r.width, h: r.height }
  }
  throw new Error(`“${text}” is not there`)
}, text)
const box = (t) => t.page.getByPlaceholder(/Ask or tell/)

/** Say something in the chat: typed, then sent. */
const ask = async (t, text, o = {}) => {
  await t.expectTurn({ title: o.title })
  await t.type(text, { target: box(t), on: o.on, cps: o.cps ?? 36, every: 3 })
  // A new chat answers at the top, so the camera is there first.
  if ('to' in o) t.push({ kind: 'cam', rect: o.to ? await t.rect(o.to) : null, ...near, dur: 14 })
  await t.page.keyboard.press('Enter')
  await t.settle(300)
  await t.show({ fade: 3 })
}
/** An answer, in which a new step takes the place of the last at once: a slow
 *  fade between two lists is a list of doubled words. */
const play = async (t, script, o) => {
  const n = t.beat.events.length
  await t.turn(script, o)
  for (const e of t.beat.events.slice(n)) if (e.kind === 'still') e.fade = 2
}
/** What was agreed to on the card is done: `then` of the click that says so. */
const agreed = (t, name, summary) => () => t.eval(([callId, name, summary]) =>
  window.__jlTurns.now.onEvent({ type: 'toolFinished', callId, name, ok: true, summary }), [`call-${t.calls}`, name, summary])
/** Wait until two pictures in a row are the same: a page that is still
 *  filling in is not photographed. */
const quiet = async (t) => {
  for (let i = 0, last = null; t.live && i < 8; i++) {
    const now = (await t.page.screenshot({ type: 'jpeg', quality: 60 })).toString('base64')
    if (now === last) return
    last = now
    await t.wait(400)
  }
}
const settings = async (t, tab, part, title) => {
  await t.eval(async (a) => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings(...a), [tab, part])
  await t.page.getByRole('heading', { name: title, exact: true }).first().waitFor({ timeout: 20000 })
  await t.settle(900)
  await quiet(t)
}
const run = (t, name, arg) => t.eval(([n, a]) => window.__as[n](a), [name, arg])
/** Time goes by, and the top bar knows it. */
const later = async (t, s) => {
  await t.later(s)
  await run(t, 'clock')
}
/** The camera is there at once, for a screen that is new all over. */
const cut = async (t, target, on, o = {}) =>
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: o.pad ?? 1, max: o.max ?? 2.6, on, dur: 2 })
/** Where something stands in the week: its whole tile, not its words. */
const tile = (t, text) => t.eval((text) => {
  let el = [...document.querySelectorAll('main.cal *')].find((e) => !e.children.length && e.textContent.trim() === text)
  while (el && getComputedStyle(el).position !== 'absolute') el = el.parentElement
  const r = el.getBoundingClientRect()
  return { x: r.x, y: r.y, w: r.width, h: r.height }
}, text)

export default {
  id: 'assistant',
  title: 'Working with Jatayu',
  promise: 'Small jobs to hand over today.',
  about: 'Ask about what’s on screen, hand over a whole job, and let Jatayu look things up, keep watch and fill in a form.',
  app: 'assistant',
  symbol: 'wing',
  help: ['assistant', 'memory'],
  open: { section: 'calendar', ...staging },

  stage: async (t) => {
    // The bird holds still: drawn sixty times a second, it is most of the
    // work of taking a picture, and no two pictures are the same.
    await t.page.emulateMedia({ reducedMotion: 'reduce' })
    await t.eval(() => window.__as.ready())
    await t.wait(1500)
    await t.page.mouse.move(640, 24)
  },

  beats: [
    {
      id: 'see',
      chapter: 'Ask about what you see',
      say: 'A week is full of small jobs. Hand some to Jatayu. Press A in any app to open the chat. This line is what it can see, so you can say “this.”',
      film: async (t) => {
        await t.show()
        await t.click(t.page.getByText('Focus: spread 16').first(), { on: 'Hand', settle: 700, away: AWAY })
        t.hide()
        await t.press('a', { label: 'Ask Jatayu', on: 'A#2', settle: 1200, do: async () => {
          await t.page.keyboard.press('a')
          await run(t, 'fold')
          await t.page.locator('.seen').waitFor({ timeout: 30000 })
          // The bird is drawn for the first time, and the page waits for it.
          await t.wait(2500)
          await t.eval(() => new Promise((r) => requestAnimationFrame(() => r())))
        } })
        await t.look(WEEK_LOW, { on: 'line', ...near })
        await t.mark('.seen', { on: 'see', for: 2.4 })
      },
    },
    {
      id: 'move',
      pause: 0.8,
      say: 'Half a sentence is enough. Thursday morning’s full, so it picks the afternoon, and says what that bumps.',
      film: async (t) => {
        await ask(t, 'Move this to Thursday and tell me what it bumps', { on: 0, title: 'Move spread 16 to Thursday', cps: 48, to: null })
        await play(t, [{ tool: 'list_events', summary: '5 results', took: 0 }], { on: 'full', end: false })
        await run(t, 'move')
        await play(t, [{ tool: 'update_event', summary: 'updated event Focus: spread 16', took: 0 }], { on: 'so', end: false })
        await t.mark(await tile(t, 'Focus: spread 16'), { on: 'afternoon', for: 1.3 })
        await t.look(WEEK_TOP, { on: 'says', ...near, dur: 22 })
        await play(t, ['It’s on **Thursday, 2 to 5** now. The morning is taken: the cover is due at noon.\n\nIt bumps one task: **Ink spread 16**, due tomorrow. Shall I move that to Thursday too?'], { on: 'says', words: 3, fps: 20 })
      },
    },
    {
      id: 'ready',
      chapter: 'Hand over the whole job',
      pause: 0.85,
      say: 'Now something bigger. One request can cross your mail, notes, tasks and calendar. You see each step, then one answer.',
      film: async (t) => {
        await t.look(WEEK_LOW, { on: 0, ...near, dur: 20 })
        await ask(t, 'Yes. And get me ready for the market on the 19th', { on: 0.2, title: 'Get ready for the market' })
        await run(t, 'ink')
        await play(t, [{ tool: 'update_task', summary: 'updated task Ink spread 16', took: 0 }], { end: false })
        t.words('Mail: only from accounts you allow', { on: 'mail', for: 1.9 })
        await play(t, [{ tool: 'search_mail', args: { query: 'market stall' }, summary: '1 result', took: 0 }], { on: 'mail', end: false })
        await play(t, [{ tool: 'get_note', summary: 'Packing list for the stall', took: 0 }], { on: 'notes', end: false })
        await play(t, [{ tool: 'list_tasks', summary: '5 results', took: 0 }], { on: 'tasks', end: false })
        await t.look(null, { on: 'calendar', dur: 20 })
        await run(t, 'plan')
        await play(t, [{ tool: 'create_time_block', summary: 'created time block Write the price list', took: 0 }], { on: 'calendar', end: false })
        await t.mark(await tile(t, 'Write the price list'), { on: 'calendar>', for: 0.6 })
        await t.look(WEEK_LOW, { on: 'each', ...near, dur: 20 })
        await play(t, [cards.ready], { on: 'step>', words: 4, fps: 24 })
      },
    },
    {
      id: 'card',
      say: 'Before anything goes to somebody else, you get a card: who it’s for, and every word. Press Later, and it waits under Needs you. Or press Send. It asks before deleting for good, too.',
      film: async (t) => {
        await ask(t, 'Tell Marcus yes, and ask when I can set up', { on: 0, cps: 48 })
        await play(t, [{ tool: 'draft_reply', summary: 'created draft Re: Can you confirm the market stall by tonight?', took: 0 }, { ask: cards.send }], { on: 'somebody', end: false })
        const card = t.page.locator('.card.waiting').last()
        await t.look(await from(t, week, card, 14), { on: 'card', ...near, dur: 20 })
        await t.mark(await words(t, card, 'to Marcus Webb'), { on: 'who', for: 0.9 })
        await t.mark(card.getByText('Yes please, I’ll take stall 14').last(), { on: 'every', for: 1.2 })
        await t.mark(by(t, 'Later'), { on: 'Later', for: 1.8 })
        // Where that is, and gone before Send is pressed.
        t.words('Settings → Activity → Needs you', { on: 'waits', for: 1.7 })
        t.words('Settings → Assistant → Permissions', { on: 'asks', for: 2.2 })
        await t.click(by(t, 'Send').last(), { on: 'Send', settle: 500, away: AWAY, then: agreed(t, 'send_draft', 'queued to send message Re: Can you confirm the market stall by tonight?') })
        t.hide()
        await t.look(WEEK_LOW, near)
        await run(t, 'answered')
        await play(t, [{ tool: 'update_task', summary: 'updated task Tell Marcus about stall 14', took: 0.2 }, 'Sent, and I checked off “Tell Marcus about stall 14.”'])
      },
    },
    {
      id: 'research',
      chapter: 'Let it do the legwork',
      say: 'Some questions take real reading. Ask for research, and it works in the background while you do something else. That needs the web turned on.',
      film: async (t) => {
        await run(t, 'widen', WIDE)
        await run(t, 'fresh')
        await button(t, 'Tasks').click()
        await t.page.getByText('Market stall, December 19').first().click()
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(900)
        await t.show({ on: 0 })
        await cut(t, null, 0)
        await t.look(CHAT_LOW, { on: 0.3, ...near, dur: 20 })
        await ask(t, 'Research a printer for the 40 cards. Compare three.', { on: 'questions', title: 'A printer for the cards', cps: 48, to: CHAT_TOP })
        await run(t, 'research')
        await play(t, [{ tool: 'start_research', args: { question: cards.question }, summary: 'looking into: ' + cards.question, took: 0.3 }, 'I’ve started. I’ll come back here when it’s done.'], { on: 'research', words: 12 })
        await run(t, 'keep', ['start_research', { question: cards.question }, 'looking into: ' + cards.question])
        await t.look(null, { on: 'background', dur: 22 })
        await t.click(button(t, 'Calendar'), { on: 'do', settle: 900, away: AWAY })
        t.hide()
        await t.change(async () => run(t, 'step', ['Reading tipografiadolargo.example.com', 6]), { on: 'That' })
        t.words('Settings → Web search → Access', { on: 'That', for: 2 })
      },
    },
    {
      id: 'note',
      pause: 0.45,
      say: 'When it’s done, the card says so. So does Settings, under What Jatayu did. Open the note for the comparison, and every source.',
      film: async (t) => {
        await later(t, 11 * 60)
        await run(t, 'step', ['Reading cardwellpress.example.com', 13])
        await t.page.getByText('Reading cardwellpress.example.com').last().waitFor()
        await t.show({ on: 0 })
        // The card, and not the app's own long line under it.
        await cut(t, { x: 770, y: 131, w: 502, h: 313.75 }, 0)
        await later(t, 2 * 60)
        await run(t, 'found')
        await t.page.locator('article.job').getByText(/took 11m/).last().waitFor()
        await t.settle(500)
        await t.show({ on: 'done', fade: 3 })
        await run(t, 'shut')
        await settings(t, 'activity', 'did', 'Activity')
        await t.show({ on: 'So' })
        await cut(t, null, 'So')
        const job = t.page.locator('article.job:not(.compact)').first()
        await t.look({ x: 352, y: 48, w: 640, h: 400 }, { on: 'Settings', ...near })
        await t.mark(t.page.getByRole('tab', { name: 'What Jatayu did' }), { on: 'What', for: 0.9 })
        await t.click(job.getByRole('button', { name: 'Open note' }), { on: 'Open', settle: 900, away: AWAY, then: async () => {
          await quiet(t)
          await t.page.getByText('Cardwell Press: postcards').scrollIntoViewIfNeeded()
        } })
        // The note, without the list of notes beside it.
        await cut(t, { x: 330, y: 48, w: 950, h: 593.75 }, 'Open')
        t.hide()
        const top = await t.page.getByRole('heading', { name: 'Side by side, for 40 cards' }).boundingBox()
        const to = await t.page.getByText('Cardwell Press: postcards').boundingBox()
        const h = to.y + to.height - top.y + 24
        await t.look({ x: top.x - 32, y: top.y - 14, w: h * 1.6, h }, { on: 'comparison', ...near, dur: 20 })
        await t.mark(['Oficina Mendes: card prices', 'Tipografia do Largo: price list', 'Cardwell Press: postcards'].map((x) => t.page.getByText(x)), { on: 'every', for: 1.3 })
      },
    },
    {
      id: 'watch',
      say: 'Waiting for something? Say “tell me when,” and until when. It checks every fifteen minutes while Jatayu is running, and stops after eight hours unless you say longer.',
      film: async (t) => {
        await run(t, 'fresh')
        await t.look(null, { on: 0, dur: 12 })
        // The key that works with the caret in a note as well.
        await t.press('Control+.', { keys: ['Ctrl', '.'], label: 'Ask Jatayu while typing (⌘. on a Mac)', on: 0.1, settle: 1500 })
        await t.look(CHAT_LOW, { on: 0.9, ...near, dur: 14 })
        await ask(t, 'Tell me when the market’s stall map is up. Look until Friday.', { on: 1.4, title: 'The stall map', cps: 60, to: CHAT_TOP })
        await run(t, 'watch')
        await play(t, [{ tool: 'start_watch', args: { what: cards.watching }, summary: 'watching: ' + cards.watching, took: 0 }, 'I’ll keep an eye on the market’s page and tell you.'], { words: 12 })
        await run(t, 'keep', ['start_watch', { what: cards.watching }, 'watching: ' + cards.watching])
        const job = t.page.locator('article.job').last()
        await t.look(await from(t, chat, job, 44), { on: 'checks', ...near, dur: 20 })
        await t.mark(await words(t, job, 'Checks every 15 min'), { on: 'fifteen', for: 1.6 })
        await t.mark(await words(t, job, 'Until December 11, 6:00 PM'), { on: 'unless', for: 1.6 })
      },
    },
    {
      id: 'told',
      say: 'When it happens, you get a notification. The details are in the chat, and it stops looking.',
      film: async (t) => {
        await later(t, 4 * 3600)
        await run(t, 'told')
        await t.page.getByText('The map is up.').last().waitFor()
        const d = await deskWithNotice()
        await t.use('desk', d.surface)
        await t.show({ on: 0 })
        await d.notice()
        await t.show({ on: 'get' })
        await t.look({ x: 480, y: 0, w: 800, h: 500 }, { on: 'get', ...near, dur: 24 })
        await t.use('app')
        const job = t.page.locator('article.job').last()
        const word = t.page.getByText('The map is up.').last()
        await t.show({ on: 'details' })
        await cut(t, await from(t, chat, job, 44), 'details')
        await t.mark(word, { on: 'chat', for: 0.9 })
        await t.mark(job.getByText(/Stopped watching/).last(), { on: 'stops', for: 1.2 })
      },
    },
    {
      id: 'browser',
      chapter: 'Let it use a website',
      say: 'Some jobs mean clicking through a website. Turn on Let Jatayu use a browser, in Settings. It’s a separate Chrome, signed in to nothing.',
      film: async (t) => {
        await run(t, 'shut')
        await settings(t, 'web', 'access', 'Web search')
        await t.show({ on: 0 })
        await cut(t, null, 0)
        const sw = t.page.getByRole('switch', { name: 'Let Jatayu use a browser' })
        await t.look(WEB_PAGE, { on: 'website', ...near })
        await t.click(sw, { on: 'Let', settle: 500, away: AWAY })
        t.hide()
        t.words('On Mac and Linux, with Chrome or Chromium installed', { on: 'It’s', for: 2.4 })
      },
    },
    {
      id: 'type',
      say: 'Then say which site. It lists each page it opens. Before it types, you see the words and where they go. It won’t touch passwords or card numbers.',
      film: async (t) => {
        await run(t, 'open')
        await t.settle(900)
        await t.expectTurn({ title: 'The stall form' })
        await t.show({ on: 0 })
        await cut(t, null, 0)
        await t.look(CHAT_LOW, { on: 0.3, ...near, dur: 18 })
        await ask(t, 'Fill in the stall form at riversidemarket.example.com', { on: 0.4, title: 'The stall form', cps: 60, to: CHAT_TOP })
        await play(t, [{ tool: 'browser_open', args: { url: 'https://riversidemarket.example.com' }, summary: 'For stallholders — riversidemarket.example.com', took: 0.2 }], { on: 'page', end: false })
        await play(t, [{ tool: 'browser_click', summary: 'Your sign — riversidemarket.example.com', took: 0.2 }], { on: 'opens', end: false })
        await play(t, [{ ask: cards.type }], { on: 'Before', end: false })
        const card = t.page.locator('.card.waiting').last()
        await t.look(await from(t, chat, card, 88), { on: 'types', ...near, dur: 20 })
        await t.mark(await words(t, card, '“Weatherby Prints”'), { on: 'words', for: 0.7 })
        await t.mark(await words(t, card, '“Name on your sign”'), { on: 'where', for: 0.7 })
        await t.click(by(t, 'Type').last(), { on: 'go>', settle: 400, away: AWAY, then: agreed(t, 'browser_type', 'Your sign — riversidemarket.example.com') })
        t.hide()
        await t.look(chat(150), near)
        await play(t, [{ tool: 'browser_click', summary: 'Thank you — riversidemarket.example.com', took: 0.2 }, 'Done. Your sign will say **Weatherby Prints**.'], { words: 3 })
      },
    },
    {
      id: 'undo',
      chapter: 'You stay in charge',
      pause: 0.4,
      say: 'Jatayu starts only what you set up. Turn on the nightly review, and it also goes over your day while you sleep, and leaves suggestions. What it changes is under Changes, with an Undo. In Memory, you can fix what it knows about you.',
      film: async (t) => {
        await run(t, 'shut')
        await settings(t, 'assistant', 'proactive', 'Assistant')
        await run(t, 'nameless')
        await quiet(t)
        const review = t.page.getByRole('switch', { name: 'Let Jatayu review your day' })
        await t.show({ on: 0 })
        await cut(t, null, 0)
        // Low enough for all that comes with the switch, and the caption is
        // under what it may suggest.
        await t.look({ ...PAGE, y: 206 }, { on: 'turn', ...near })
        await t.click(review, { on: 'review', settle: 500, away: AWAY })
        t.hide()
        await run(t, 'nameless')
        t.words('Your day goes to your AI provider', { on: 'and', for: 2.2 })
        await t.mark(t.page.locator('.set-ticks').first(), { on: 'suggestions', for: 0.9 })
        await later(t, 19.8 * 3600)
        await run(t, 'overnight')
        await settings(t, 'activity', 'changes', 'Activity')
        const undo = t.page.getByRole('button', { name: /^Undo: Set/ })
        await t.show({ on: 'What#2' })
        await cut(t, PAGE, 'What#2')
        await t.mark(t.page.getByRole('tab', { name: /^Changes/ }), { on: 'Changes#2', for: 0.9 })
        await t.click(undo, { on: 'Undo', settle: 600, away: AWAY })
        t.hide()
        await settings(t, 'memory', null, 'Memory')
        await t.show({ on: 'Memory' })
        await cut(t, null, 'Memory')
        const kept = t.page.getByText('Does the most careful drawing in the morning.').first()
        await t.reveal(kept, { on: 'you#3', to: 'center', frames: 14 })
        const head = await t.page.getByText('What Jatayu has noticed').first().boundingBox()
        await t.look({ x: 600, y: head.y - 6, w: 660, h: 412 }, { on: 'fix', ...near, dur: 22 })
        await t.mark(by(t, 'Edit').nth(1), { on: 'knows', for: 1.8 })
      },
    },
    {
      id: 'recap',
      say: 'Today, press A and say “this.” Have it look something up. Tell it what you’re waiting for.',
      recap: [
        { text: 'Press A, and say “this”', on: 'press' },
        { text: 'Ask for research on one thing', on: 'Have' },
        { text: 'Say “tell me when”', on: 'tell' },
      ],
    },
  ],
}
